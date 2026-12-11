//! Installing a downloaded release over the running copy.
//!
//! A checked download is first saved ([`stage`]) and installed later, when
//! nothing is in the way. Its SHA-256 is checked again right before it is
//! used, so a file changed on disk in between is refused.
//!
//! - Windows: the release's setup exe (Inno Setup). Only copies the
//!   installer put in place update themselves. The setup runs without
//!   questions after the program quits, for the same user or all users as
//!   before.
//! - macOS: the release's disk image. It is mounted, the app is copied next
//!   to the running bundle with `ditto`, and the running bundle is renamed
//!   aside and replaced in one rename; the old bundle is deleted on the next
//!   start. Any failure puts it back.
//! - Linux: the release's `.tar.gz`. It is unpacked and its `install.sh`
//!   installs it into the same prefix as before.

use std::ffi::OsString;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use sha2::{Digest, Sha256};

use crate::{AppSpec, Error};

/// The installed copy that an update replaces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Install {
    /// Windows: the folder the installer put the program in.
    Setup {
        /// The install folder.
        dir: PathBuf,
        /// Whether it was installed for the current user or all users.
        scope: Scope,
    },
    /// macOS: the `.app` bundle.
    Bundle(PathBuf),
    /// Linux: the folder `install.sh` put the program in,
    /// `<prefix>/lib/<app>`.
    Folder(PathBuf),
}

/// Who a Windows copy was installed for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// Just the current user (`/CURRENTUSER`).
    CurrentUser,
    /// All users (`/ALLUSERS`).
    AllUsers,
}

/// What Inno Setup leaves next to the program: how an installed copy is told
/// from a bare exe.
const INNO_UNINSTALLER: &str = "unins000.exe";

/// What `install.sh` leaves next to the program (Linux).
const LINUX_UNINSTALLER: &str = "uninstall.sh";

/// Largest download accepted.
pub(crate) const MAX_DOWNLOAD: u64 = 512 * 1024 * 1024;

/// Finds the installed copy this process runs from. The error says why it
/// cannot update itself (a development build, a bare exe).
pub fn locate(spec: &AppSpec) -> Result<Install, Error> {
    let exe = std::env::current_exe().map_err(Error::io("could not find this program's path"))?;
    let exe = dunce::canonicalize(&exe).unwrap_or(exe);
    locate_from(spec, &exe, |dir| windows_install(spec, dir), writable)
}

/// `windows(dir)`: `Some(scope)` when the installer put the copy in `dir`.
/// `writable(dir)`: this process may write there (Linux).
fn locate_from(
    spec: &AppSpec,
    exe: &Path,
    windows: impl Fn(&Path) -> Option<Scope>,
    writable: impl Fn(&Path) -> bool,
) -> Result<Install, Error> {
    let page = format!("https://github.com/{}/releases/latest", spec.repo);
    if cfg!(target_os = "macos") {
        // …/grit.app/Contents/MacOS/grit
        let bundle = exe
            .parent()
            .and_then(Path::parent)
            .and_then(Path::parent)
            .filter(|b| b.extension().is_some_and(|e| e == "app"))
            .ok_or_else(|| {
                Error::NotInstalled(format!(
                    "this copy is not in an app bundle, so it cannot update itself; \
                     download the new version from {page}"
                ))
            })?;
        Ok(Install::Bundle(bundle.to_path_buf()))
    } else if cfg!(target_os = "linux") {
        let dir = exe
            .parent()
            .filter(|d| d.join(LINUX_UNINSTALLER).is_file())
            .ok_or_else(|| {
                Error::NotInstalled(format!(
                    "this copy was not installed with install.sh, so it cannot update \
                     itself; download the new version from {page}"
                ))
            })?;
        if !writable(dir) {
            return Err(Error::NotInstalled(format!(
                "this copy is installed for all users in {}: download the new version \
                 from {page} and run its install.sh with sudo",
                dir.display()
            )));
        }
        Ok(Install::Folder(dir.to_path_buf()))
    } else if cfg!(windows) {
        let not_installed = || {
            Error::NotInstalled(format!(
                "this copy was not put in place by the installer, so it cannot update \
                 itself; download the new version from {page}"
            ))
        };
        let dir = exe.parent().ok_or_else(not_installed)?;
        let scope = windows(dir).ok_or_else(not_installed)?;
        Ok(Install::Setup {
            dir: dir.to_path_buf(),
            scope,
        })
    } else {
        Err(Error::Unsupported)
    }
}

/// Whether this process can create files in `dir`.
fn writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".dg-update-probe-{}", std::process::id()));
    let ok = fs::write(&probe, b"").is_ok();
    let _ = fs::remove_file(&probe);
    ok
}

/// `Some(scope)` when Inno Setup installed the app in `dir`: its uninstall
/// entry names `dir`, or its uninstaller is there.
#[cfg(windows)]
fn windows_install(spec: &AppSpec, dir: &Path) -> Option<Scope> {
    use windows_registry::{CURRENT_USER, LOCAL_MACHINE};
    let key = spec.inno_uninstall_key();
    let registered = [(CURRENT_USER, Scope::CurrentUser), (LOCAL_MACHINE, Scope::AllUsers)]
        .into_iter()
        .find(|(root, _)| {
            root.open(&key)
                .and_then(|k| k.get_string("InstallLocation"))
                .is_ok_and(|location| same_folder(Path::new(&location), dir))
        })
        .map(|(_, scope)| scope);
    registered.or_else(|| dir.join(INNO_UNINSTALLER).is_file().then(|| scope_by_path(dir)))
}

#[cfg(not(windows))]
fn windows_install(_: &AppSpec, dir: &Path) -> Option<Scope> {
    dir.join(INNO_UNINSTALLER)
        .is_file()
        .then(|| scope_by_path(dir))
}

/// Without an uninstall entry: a copy under `%LOCALAPPDATA%` is the
/// user's own.
fn scope_by_path(dir: &Path) -> Scope {
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    match local {
        Some(local) if starts_with_folder(dir, &local) => Scope::CurrentUser,
        _ => Scope::AllUsers,
    }
}

/// Paths of the same folder, ignoring case and a trailing separator.
#[cfg(windows)]
fn same_folder(a: &Path, b: &Path) -> bool {
    norm(a) == norm(b)
}

fn starts_with_folder(path: &Path, folder: &Path) -> bool {
    let (path, folder) = (norm(path), norm(folder));
    path.strip_prefix(&folder)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['\\', '/']))
}

fn norm(p: &Path) -> String {
    let p = dunce::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    p.to_string_lossy()
        .trim_end_matches(['\\', '/'])
        .to_lowercase()
}

/// Checks the download against the SHA-256 from `SHA256SUMS.txt`.
pub fn verify(bytes: &[u8], expected_hex: &str) -> Result<(), Error> {
    check_hash(&hex(&Sha256::digest(bytes)), expected_hex)
}

fn check_hash(actual: &str, expected_hex: &str) -> Result<(), Error> {
    if actual.eq_ignore_ascii_case(expected_hex) {
        Ok(())
    } else {
        Err(Error::Damaged {
            actual: actual.to_string(),
            expected: expected_hex.to_string(),
        })
    }
}

fn hex(digest: &[u8]) -> String {
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// A checked installer saved on disk, waiting to be installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Staged {
    /// The release's version.
    pub version: String,
    /// The setup exe, disk image or archive.
    pub path: PathBuf,
    /// Its SHA-256 as checked against `SHA256SUMS.txt`, in hex.
    pub sha256: String,
}

/// What the saved file ends with, for the kind of install.
fn staged_ext(target: &Install) -> &'static str {
    match target {
        Install::Setup { .. } => "-setup.exe",
        Install::Bundle(_) => ".dmg",
        Install::Folder(_) => ".tar.gz",
    }
}

fn staged_path(spec: &AppSpec, target: &Install, downloads: &Path, version: &str) -> PathBuf {
    downloads.join(format!("{}-{version}{}", spec.name, staged_ext(target)))
}

/// Saves the release `version`'s installer in `downloads` after checking it
/// against `sha256`, until [`install`] or [`relaunch`] uses it.
pub fn stage(
    spec: &AppSpec,
    target: &Install,
    downloads: &Path,
    version: &str,
    download: &[u8],
    sha256: &str,
) -> Result<Staged, Error> {
    verify(download, sha256)?;
    fs::create_dir_all(downloads)
        .map_err(Error::io(format!("could not make {}", downloads.display())))?;
    let path = staged_path(spec, target, downloads, version);
    // Not a file someone else put there first.
    let _ = fs::remove_file(&path);
    fs::write(&path, download).map_err(Error::io(format!("could not save {}", path.display())))?;
    Ok(Staged {
        version: version.to_string(),
        path,
        sha256: sha256.to_ascii_lowercase(),
    })
}

/// Opens the staged file and checks its SHA-256 again. On Windows nobody
/// can change, rename or delete it while the returned file is open.
fn open_checked(staged: &Staged) -> Result<fs::File, Error> {
    let path = &staged.path;
    let mut file =
        open_locked(path).map_err(Error::io(format!("could not open {}", path.display())))?;
    let mut hasher = Sha256::new();
    let mut chunk = vec![0; 64 * 1024];
    loop {
        let read = file
            .read(&mut chunk)
            .map_err(Error::io(format!("could not read {}", path.display())))?;
        if read == 0 {
            break;
        }
        hasher.update(&chunk[..read]);
    }
    check_hash(&hex(&hasher.finalize()), &staged.sha256)
        .map_err(|_| Error::ChangedOnDisk(path.clone()))?;
    Ok(file)
}

#[cfg(windows)]
fn open_locked(path: &Path) -> std::io::Result<fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    // Others may read it, as running it does, but not write or delete it.
    const FILE_SHARE_READ: u32 = 0x1;
    fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(path)
}

#[cfg(not(windows))]
fn open_locked(path: &Path) -> std::io::Result<fs::File> {
    fs::File::open(path)
}

/// Reads the staged file, checking that it is still what was downloaded.
fn read_checked(staged: &Staged) -> Result<Vec<u8>, Error> {
    let bytes = fs::read(&staged.path)
        .map_err(Error::io(format!("could not read {}", staged.path.display())))?;
    verify(&bytes, &staged.sha256).map_err(|_| Error::ChangedOnDisk(staged.path.clone()))?;
    Ok(bytes)
}

/// How a Windows setup runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Setup {
    /// How much of it the user sees.
    pub show: Show,
    /// Extra `/NAME=value` switches the app's installer script reads, such
    /// as `/OPEN=<file>` to open after a relaunch.
    pub params: Vec<(String, String)>,
}

impl Default for Setup {
    fn default() -> Self {
        Setup {
            show: Show::Progress,
            params: Vec::new(),
        }
    }
}

/// How much of a Windows setup the user sees.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Show {
    /// A progress window, and the administrator prompt if it needs one
    /// (`/SILENT`).
    Progress,
    /// Nothing: for a service that runs as SYSTEM (`/VERYSILENT`).
    Nothing,
}

/// The setup's command line. It keeps the folder and tasks of the
/// installed copy (Inno Setup reads them from the uninstall entry).
fn setup_args(spec: &AppSpec, scope: Scope, setup: &Setup, relaunch: bool) -> Vec<String> {
    let mut args: Vec<String> = vec![
        match setup.show {
            Show::Progress => "/SILENT",
            Show::Nothing => "/VERYSILENT",
        }
        .into(),
        "/SUPPRESSMSGBOXES".into(),
        "/NORESTART".into(),
        "/SP-".into(),
    ];
    if spec.install_scopes {
        args.push(
            match scope {
                Scope::CurrentUser => "/CURRENTUSER",
                Scope::AllUsers => "/ALLUSERS",
            }
            .into(),
        );
    }
    if relaunch {
        // `Relaunch` in the app's installer.iss.
        args.push("/RELAUNCH=yes".into());
    }
    for (name, value) in &setup.params {
        args.push(format!("/{name}={value}"));
    }
    args
}

/// Runs the staged setup without waiting for it, after checking that it is
/// still what was downloaded.
fn start_setup(
    spec: &AppSpec,
    scope: Scope,
    staged: &Staged,
    setup: &Setup,
    relaunch: bool,
) -> Result<Child, Error> {
    // Held open until it runs, so it cannot be swapped after the check.
    let _checked = open_checked(staged)?;
    Command::new(&staged.path)
        .args(setup_args(spec, scope, setup, relaunch))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(Error::io(format!("could not start {}", staged.path.display())))
}

/// Installs the staged release over `target`.
///
/// On Windows this starts the setup and returns it: it replaces this
/// program, so the caller quits (or, for a service, waits to be stopped).
/// On macOS and Linux the install is done when this returns `None`.
pub fn install(
    spec: &AppSpec,
    target: &Install,
    staged: &Staged,
    setup: &Setup,
) -> Result<Option<Child>, Error> {
    match target {
        Install::Setup { scope, .. } => start_setup(spec, *scope, staged, setup, false).map(Some),
        Install::Bundle(bundle) => {
            let dmg = read_checked(staged)?;
            install_bundle(spec, bundle, &dmg).map(|()| None)
        }
        Install::Folder(dir) => {
            let archive = read_checked(staged)?;
            install_folder(spec, dir, &archive).map(|()| None)
        }
    }
}

/// Installs the staged release and starts the new version with `args`; the
/// caller then quits. On Windows the setup starts it after installing,
/// with `setup.params` for the installer script to pass on.
pub fn relaunch(
    spec: &AppSpec,
    target: &Install,
    staged: &Staged,
    setup: &Setup,
    args: &[OsString],
) -> Result<(), Error> {
    let started = |r: std::io::Result<Child>| {
        r.map(drop)
            .map_err(Error::io("could not start the new version"))
    };
    match target {
        Install::Setup { scope, .. } => start_setup(spec, *scope, staged, setup, true).map(drop),
        Install::Bundle(bundle) => {
            install(spec, target, staged, setup)?;
            started(
                Command::new("open")
                    .arg("-n")
                    .arg(bundle)
                    .arg("--args")
                    .args(args)
                    .spawn(),
            )
        }
        Install::Folder(dir) => {
            install(spec, target, staged, setup)?;
            let exe = std::env::current_exe()
                .ok()
                .and_then(|e| e.file_name().map(PathBuf::from))
                .unwrap_or_else(|| spec.name.into());
            started(Command::new(dir.join(exe)).args(args).spawn())
        }
    }
}

fn macos_staging(spec: &AppSpec) -> String {
    format!(".{}-update", spec.name)
}

fn macos_old_bundle(spec: &AppSpec) -> String {
    format!(".{}-old.app", spec.name)
}

/// Deletes what an earlier update left behind. Errors are ignored: the
/// setup that started this process may still be running.
pub fn cleanup(spec: &AppSpec, target: &Install, downloads: &Path) {
    let prefix = format!("{}-", spec.name);
    let suffix = staged_ext(target);
    for entry in fs::read_dir(downloads).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with(&prefix) && name.ends_with(suffix) {
            let _ = fs::remove_file(entry.path());
        }
    }
    if let Install::Bundle(bundle) = target
        && let Some(parent) = bundle.parent()
    {
        let _ = fs::remove_dir_all(parent.join(macos_old_bundle(spec)));
        let _ = fs::remove_dir_all(parent.join(macos_staging(spec)));
    }
}

/// A folder of its own in the temp folder, removed afterwards.
#[cfg(unix)]
fn scratch(spec: &AppSpec) -> PathBuf {
    std::env::temp_dir().join(format!("{}-update-{}", spec.name, std::process::id()))
}

/// Mounts the disk image, copies its app next to `bundle` and swaps it in.
#[cfg(target_os = "macos")]
fn install_bundle(spec: &AppSpec, bundle: &Path, dmg: &[u8]) -> Result<(), Error> {
    let parent = bundle
        .parent()
        .ok_or_else(|| Error::NotInstalled("the app has no parent folder".into()))?;
    let app_name = bundle
        .file_name()
        .ok_or_else(|| Error::NotInstalled("the app has no name".into()))?
        .to_owned();
    let staging = parent.join(macos_staging(spec));
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(&staging)
        .map_err(Error::io(format!("could not write to {}", parent.display())))?;
    let result = copy_from_image(spec, dmg, &staging).and_then(|new_app| {
        let old = parent.join(macos_old_bundle(spec));
        let _ = fs::remove_dir_all(&old);
        fs::rename(bundle, &old)
            .map_err(Error::io(format!("could not replace {}", bundle.display())))?;
        if let Err(err) = fs::rename(&new_app, parent.join(&app_name)) {
            let _ = fs::rename(&old, bundle);
            return Err(Error::Io {
                action: format!("could not replace {}", bundle.display()),
                source: err,
            });
        }
        Ok(())
    });
    let _ = fs::remove_dir_all(&staging);
    result
}

/// Copies the app bundle from the disk image into `staging`.
#[cfg(target_os = "macos")]
fn copy_from_image(spec: &AppSpec, dmg: &[u8], staging: &Path) -> Result<PathBuf, Error> {
    let scratch = scratch(spec);
    let _ = fs::remove_dir_all(&scratch);
    let mount = scratch.join("mount");
    fs::create_dir_all(&mount).map_err(Error::io(format!("could not make {}", mount.display())))?;
    let image = scratch.join("update.dmg");
    let result = (|| {
        fs::write(&image, dmg).map_err(Error::io("could not save the disk image"))?;
        run(Command::new("hdiutil")
            .args([
                "attach",
                "-nobrowse",
                "-readonly",
                "-noautoopen",
                "-mountpoint",
            ])
            .arg(&mount)
            .arg(&image))?;
        // ditto keeps permissions, symbolic links and the code signature.
        let copied = run(Command::new("ditto")
            .arg(mount.join(spec.bundle))
            .arg(staging.join(spec.bundle)));
        if run(Command::new("hdiutil").arg("detach").arg(&mount)).is_err() {
            let _ = run(Command::new("hdiutil")
                .args(["detach", "-force"])
                .arg(&mount));
        }
        copied
    })();
    let _ = fs::remove_dir_all(&scratch);
    result?;
    let new_app = staging.join(spec.bundle);
    if !new_app.join("Contents/Info.plist").is_file() {
        return Err(Error::Command {
            program: "hdiutil".into(),
            output: format!("the disk image has no {}", spec.bundle),
        });
    }
    Ok(new_app)
}

#[cfg(not(target_os = "macos"))]
fn install_bundle(_: &AppSpec, _: &Path, _: &[u8]) -> Result<(), Error> {
    Err(Error::Unsupported)
}

/// Unpacks the release archive and runs its `install.sh` for the prefix
/// `dir` was installed under (`<prefix>/lib/<app>`).
#[cfg(unix)]
fn install_folder(spec: &AppSpec, dir: &Path, archive: &[u8]) -> Result<(), Error> {
    let prefix = dir
        .parent()
        .and_then(Path::parent)
        .ok_or_else(|| Error::NotInstalled("cannot tell where the app is installed".into()))?;
    let scratch = scratch(spec);
    let _ = fs::remove_dir_all(&scratch);
    let unpacked = scratch.join("unpacked");
    fs::create_dir_all(&unpacked)
        .map_err(Error::io(format!("could not make {}", scratch.display())))?;
    let result = (|| {
        let file = scratch.join("update.tar.gz");
        fs::write(&file, archive).map_err(Error::io("could not save the download"))?;
        run(Command::new("tar")
            .arg("-xzf")
            .arg(&file)
            .arg("-C")
            .arg(&unpacked))?;
        // One folder, <name>-<version>-linux-<arch>, holding install.sh.
        let script = fs::read_dir(&unpacked)
            .map_err(Error::io(format!("could not read {}", unpacked.display())))?
            .flatten()
            .map(|e| e.path().join("install.sh"))
            .find(|p| p.is_file())
            .ok_or_else(|| Error::Command {
                program: "tar".into(),
                output: "the download has no install.sh".into(),
            })?;
        run(Command::new("sh").arg(&script).arg("--prefix").arg(prefix))
    })();
    let _ = fs::remove_dir_all(&scratch);
    result
}

#[cfg(not(unix))]
fn install_folder(_: &AppSpec, _: &Path, _: &[u8]) -> Result<(), Error> {
    Err(Error::Unsupported)
}

/// Runs a command; its error output becomes the error.
#[cfg(unix)]
fn run(cmd: &mut Command) -> Result<(), Error> {
    let program = cmd.get_program().to_string_lossy().into_owned();
    let out = cmd
        .output()
        .map_err(Error::io(format!("could not run {program}")))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(Error::Command {
            program,
            output: String::from_utf8_lossy(&out.stderr).trim().to_string(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPEC: AppSpec = crate::app_spec! {
        name: "dgtest",
        env: "DG_UPDATE_TEST",
        bundle: "dgtest.app",
        inno_app_id: "{00000000-0000-0000-0000-000000000000}",
    };

    fn sha256(bytes: &[u8]) -> String {
        hex(&Sha256::digest(bytes))
    }

    fn setup_target(dir: &Path) -> Install {
        Install::Setup {
            dir: dir.to_path_buf(),
            scope: Scope::CurrentUser,
        }
    }

    #[test]
    fn a_download_must_match_its_sha256() {
        let empty = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
        assert!(verify(b"", empty).is_ok());
        assert!(verify(b"", &empty.to_uppercase()).is_ok());
        let e = verify(b"x", empty).unwrap_err();
        assert!(e.to_string().contains("damaged"), "{e}");
    }

    #[test]
    fn the_setup_keeps_the_scope_and_passes_the_apps_params() {
        let setup = Setup {
            show: Show::Progress,
            params: vec![("OPEN".into(), r"C:\Models\A duck.glb".into())],
        };
        assert_eq!(
            setup_args(&SPEC, Scope::AllUsers, &setup, true),
            [
                "/SILENT",
                "/SUPPRESSMSGBOXES",
                "/NORESTART",
                "/SP-",
                "/ALLUSERS",
                "/RELAUNCH=yes",
                r"/OPEN=C:\Models\A duck.glb"
            ]
        );
        assert_eq!(
            setup_args(&SPEC, Scope::CurrentUser, &Setup::default(), false)[4],
            "/CURRENTUSER"
        );
    }

    #[test]
    fn an_admin_only_installer_gets_no_scope_switch() {
        let admin = AppSpec {
            install_scopes: false,
            ..SPEC
        };
        let quiet = Setup {
            show: Show::Nothing,
            params: vec![],
        };
        assert_eq!(
            setup_args(&admin, Scope::AllUsers, &quiet, false),
            ["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/SP-"]
        );
    }

    #[test]
    fn only_an_installed_copy_can_update_itself() {
        let yes = |_: &Path| true;
        if cfg!(target_os = "macos") {
            let exe = Path::new("/Applications/dgtest.app/Contents/MacOS/dgtest");
            assert_eq!(
                locate_from(&SPEC, exe, |_| None, yes).unwrap(),
                Install::Bundle("/Applications/dgtest.app".into())
            );
            let bare = locate_from(&SPEC, Path::new("/usr/local/bin/dgtest"), |_| None, yes);
            assert!(matches!(bare, Err(Error::NotInstalled(_))));
        } else if cfg!(windows) {
            let exe = Path::new(r"C:\Program Files\dgtest\dgtest.exe");
            let e = locate_from(&SPEC, exe, |_| None, yes).unwrap_err();
            assert!(e.to_string().contains("not put in place by the installer"));
            assert!(e.to_string().contains("directivegames/dg-app-kit/releases"));
            assert_eq!(
                locate_from(&SPEC, exe, |_| Some(Scope::AllUsers), yes).unwrap(),
                Install::Setup {
                    dir: r"C:\Program Files\dgtest".into(),
                    scope: Scope::AllUsers
                }
            );
        } else if cfg!(target_os = "linux") {
            let dir = tempfile::tempdir().unwrap();
            let exe = dir.path().join("dgtest");
            assert!(locate_from(&SPEC, &exe, |_| None, yes).is_err());
            fs::write(dir.path().join(LINUX_UNINSTALLER), b"").unwrap();
            assert_eq!(
                locate_from(&SPEC, &exe, |_| None, yes).unwrap(),
                Install::Folder(dir.path().to_path_buf())
            );
            let e = locate_from(&SPEC, &exe, |_| None, |_| false).unwrap_err();
            assert!(e.to_string().contains("sudo"), "{e}");
        }
    }

    /// The uninstall entry's folder is compared with the running copy's.
    #[cfg(windows)]
    #[test]
    fn the_same_folder_ignores_case_and_a_trailing_separator() {
        let dir = std::env::temp_dir();
        let upper = PathBuf::from(format!("{}\\", dir.to_string_lossy().to_uppercase()));
        assert!(same_folder(&upper, &dir));
        assert!(!same_folder(&dir.join("other"), &dir));
    }

    #[test]
    fn a_copy_without_an_uninstall_entry_is_scoped_by_its_folder() {
        let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) else {
            return;
        };
        assert_eq!(
            scope_by_path(&local.join("Programs").join("dgtest")),
            Scope::CurrentUser
        );
        assert_eq!(
            scope_by_path(Path::new(r"C:\Program Files\dgtest")),
            Scope::AllUsers
        );
    }

    #[test]
    fn the_setup_is_saved_and_cleaned_up_later() {
        let downloads = tempfile::tempdir().unwrap();
        let target = setup_target(downloads.path());
        let staged = stage(
            &SPEC,
            &target,
            downloads.path(),
            "9.9.9",
            b"setup",
            &sha256(b"setup"),
        )
        .unwrap();
        assert_eq!(staged.path, downloads.path().join("dgtest-9.9.9-setup.exe"));
        assert_eq!(fs::read(&staged.path).unwrap(), b"setup");
        let other = downloads.path().join("other-1.0.0-setup.exe");
        fs::write(&other, b"").unwrap();
        cleanup(&SPEC, &target, downloads.path());
        assert!(!staged.path.exists());
        assert!(other.exists(), "another app's download stays");
    }

    #[test]
    fn a_download_that_does_not_match_is_not_saved() {
        let downloads = tempfile::tempdir().unwrap();
        let target = setup_target(downloads.path());
        let e = stage(
            &SPEC,
            &target,
            downloads.path(),
            "9.9.9",
            b"setup",
            &sha256(b"other"),
        )
        .unwrap_err();
        assert!(matches!(e, Error::Damaged { .. }));
        assert!(!staged_path(&SPEC, &target, downloads.path(), "9.9.9").exists());
    }

    #[test]
    fn a_download_changed_after_it_was_saved_is_not_installed() {
        let downloads = tempfile::tempdir().unwrap();
        for target in [
            setup_target(downloads.path()),
            Install::Bundle(downloads.path().join("dgtest.app")),
            Install::Folder(downloads.path().join("lib/dgtest")),
        ] {
            let staged = stage(
                &SPEC,
                &target,
                downloads.path(),
                "9.9.9",
                b"setup",
                &sha256(b"setup"),
            )
            .unwrap();
            fs::write(&staged.path, b"something else").unwrap();
            let e = install(&SPEC, &target, &staged, &Setup::default()).unwrap_err();
            assert!(matches!(e, Error::ChangedOnDisk(_)), "{e}");
            assert!(e.to_string().contains("changed after it was downloaded"));
        }
    }

    /// The check holds the file open while the setup starts; that must not
    /// stop it from starting. This test's own program stands in for it.
    #[cfg(windows)]
    #[test]
    fn a_checked_setup_starts() {
        let downloads = tempfile::tempdir().unwrap();
        let target = setup_target(downloads.path());
        let exe = fs::read(std::env::current_exe().unwrap()).unwrap();
        let staged = stage(
            &SPEC,
            &target,
            downloads.path(),
            "9.9.9",
            &exe,
            &sha256(&exe),
        )
        .unwrap();
        // The setup's switches pick no test here, so it runs none.
        let quiet = Setup {
            show: Show::Nothing,
            params: vec![],
        };
        let mut child = install(&SPEC, &target, &staged, &quiet).unwrap().unwrap();
        assert!(child.wait().unwrap().success());
    }

    /// A release archive like `dg-dist` makes, installed by its own
    /// install.sh into the prefix of the running copy.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_folder_is_replaced_by_the_archives_install_script() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        let installed = dir.join("prefix/lib/dgtest");
        fs::create_dir_all(&installed).unwrap();
        fs::write(installed.join("dgtest"), b"old").unwrap();

        let package = dir.join("src/dgtest-9.9.9-linux-x64");
        fs::create_dir_all(&package).unwrap();
        fs::write(package.join("dgtest"), b"new").unwrap();
        fs::write(
            package.join("install.sh"),
            "set -e\nhere=$(dirname \"$0\")\n[ \"$1\" = --prefix ]\n\
             cp \"$here/dgtest\" \"$2/lib/dgtest/dgtest\"\n",
        )
        .unwrap();
        let archive = dir.join("a.tar.gz");
        run(Command::new("tar")
            .arg("-czf")
            .arg(&archive)
            .arg("-C")
            .arg(dir.join("src"))
            .arg("dgtest-9.9.9-linux-x64"))
        .unwrap();
        let bytes = fs::read(&archive).unwrap();
        let target = Install::Folder(installed.clone());
        let staged = stage(
            &SPEC,
            &target,
            &dir.join("downloads"),
            "9.9.9",
            &bytes,
            &sha256(&bytes),
        )
        .unwrap();
        assert!(
            install(&SPEC, &target, &staged, &Setup::default())
                .unwrap()
                .is_none()
        );
        assert_eq!(fs::read(installed.join("dgtest")).unwrap(), b"new");
    }

    /// A disk image like the release's, made with hdiutil.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_bundle_is_replaced_from_a_disk_image() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        let bundle = dir.join("dgtest.app");
        fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
        fs::write(bundle.join("Contents/Info.plist"), b"old").unwrap();
        fs::write(bundle.join("Contents/MacOS/dgtest"), b"old bin").unwrap();

        let content = dir.join("image");
        let new_app = content.join("dgtest.app/Contents/MacOS");
        fs::create_dir_all(&new_app).unwrap();
        fs::write(content.join("dgtest.app/Contents/Info.plist"), b"new").unwrap();
        fs::write(new_app.join("dgtest"), b"new bin").unwrap();
        fs::set_permissions(new_app.join("dgtest"), fs::Permissions::from_mode(0o755)).unwrap();
        let dmg = dir.join("test.dmg");
        run(Command::new("hdiutil")
            .args([
                "create",
                "-volname",
                "dgtest",
                "-fs",
                "HFS+",
                "-format",
                "UDZO",
                "-srcfolder",
            ])
            .arg(&content)
            .arg(&dmg))
        .unwrap();

        let target = Install::Bundle(bundle.clone());
        let downloads = dir.join("downloads");
        let bad = stage(
            &SPEC,
            &target,
            &downloads,
            "9.9.8",
            b"not a disk image",
            &sha256(b"not a disk image"),
        )
        .unwrap();
        assert!(install(&SPEC, &target, &bad, &Setup::default()).is_err());
        assert_eq!(
            fs::read(bundle.join("Contents/Info.plist")).unwrap(),
            b"old"
        );

        let image = fs::read(&dmg).unwrap();
        let staged = stage(&SPEC, &target, &downloads, "9.9.9", &image, &sha256(&image)).unwrap();
        // Staging leaves the bundle as it is: it is swapped at restart.
        assert_eq!(
            fs::read(bundle.join("Contents/Info.plist")).unwrap(),
            b"old"
        );
        install(&SPEC, &target, &staged, &Setup::default()).unwrap();
        let bin = bundle.join("Contents/MacOS/dgtest");
        assert_eq!(fs::read(&bin).unwrap(), b"new bin");
        let mode = fs::metadata(&bin).unwrap().permissions().mode();
        assert_eq!(mode & 0o111, 0o111, "executable bit");
        assert!(dir.join(macos_old_bundle(&SPEC)).is_dir());
        assert!(!dir.join(macos_staging(&SPEC)).exists());
        cleanup(&SPEC, &target, &downloads);
        assert!(!dir.join(macos_old_bundle(&SPEC)).exists());
        assert!(!staged.path.exists());
    }
}
