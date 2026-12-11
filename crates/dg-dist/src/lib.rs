//! `cargo xtask dist` for desktop apps that update with `dg-update`.
//!
//! An app's `xtask` describes what it ships in a [`Dist`] and calls
//! [`main`]. `cargo xtask dist` then:
//!
//! 1. builds the release with `<env>_DIST=1` (so the build checks for
//!    updates) in `target/dist/build`, and on macOS runs
//!    `platform/macos/bundle.sh`, which must leave the app in
//!    `target/macos/<bundle>`;
//! 2. stages the files in `target/dist/<name>-<version>-<platform>/`, with
//!    `platform/<os>/README.txt` (`@VERSION@` filled in), the licences and
//!    `THIRD-PARTY-NOTICES.txt`;
//! 3. signs and packages them:
//!    - Windows: `<env>_SIGN` signs each exe and DLL and the setup; Inno
//!      Setup compiles `platform/windows/installer.iss`;
//!    - macOS: with a Developer ID `SIGN_IDENTITY` and `APPLE_ID`,
//!      `APPLE_TEAM_ID` and `APPLE_APP_SPECIFIC_PASSWORD`, Apple notarizes
//!      the app and the disk image, and the tickets are stapled;
//!    - Linux: a `.tar.gz` of the staged folder, which holds `install.sh`.
//!
//! The file names are [`AppSpec::asset_name`]'s, the names the updater
//! looks for.

pub mod notices;

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

pub use dg_update::{AppSpec, Platform};
pub use notices::{Extra, Package};

/// What an app ships, for `cargo xtask`.
#[derive(Clone, Copy)]
pub struct Dist<'a> {
    /// The app, as its updater knows it.
    pub spec: AppSpec,
    /// The app's name for people: the disk image's volume name and the
    /// notices' title.
    pub title: &'a str,
    /// The workspace root.
    pub root: &'a Path,
    /// Crates to build (`cargo build -p`).
    pub packages: &'a [&'a str],
    /// Built files to stage on Windows, from the release folder: exes and
    /// DLLs. These are signed with `<env>_SIGN`.
    pub windows: &'a [&'a str],
    /// Built files to stage on Linux, from the release folder. Empty: no
    /// Linux release.
    pub linux: &'a [&'a str],
    /// Other files to stage on Linux: (path from the root, path in the
    /// package). It must include `install.sh`.
    pub linux_files: &'a [(&'a str, &'a str)],
    /// The app's own licence files: (path from the root, name in the
    /// package).
    pub licenses: &'a [(&'a str, &'a str)],
    /// Third-party notices, if the app ships them.
    pub notices: Option<Notices<'a>>,
    /// More `cargo xtask` commands of the app's own.
    pub commands: &'a [Task<'a>],
}

/// Which crates' dependencies make up the third-party notices.
#[derive(Clone, Copy)]
pub struct Notices<'a> {
    /// The workspace crates whose code ships.
    pub shipped: &'a [&'a str],
    /// Licences of code vendored inside crates that their own licence files
    /// miss: (workspace root, packages) to extras.
    pub extras: Option<ExtrasFn>,
}

/// Finds the licences of vendored code: (workspace root, packages) to
/// extras.
pub type ExtrasFn = fn(&Path, &[Package]) -> Result<Vec<Extra>, String>;

/// A `cargo xtask` command of the app's own.
#[derive(Clone, Copy)]
pub struct Task<'a> {
    /// The command's name.
    pub name: &'a str,
    /// Its lines in the usage text.
    pub usage: &'a str,
    /// What it does, given the arguments after its name.
    pub run: fn(&[String]) -> Result<(), String>,
}

/// Runs `cargo xtask` with the process arguments.
pub fn main(dist: &Dist) -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(dist, &args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}

/// Runs one `cargo xtask` command.
pub fn run(dist: &Dist, args: &[String]) -> Result<(), String> {
    let rest = args.get(1..).unwrap_or_default();
    match args.first().map(String::as_str) {
        Some("dist") => self::dist(dist, rest),
        Some("notices") if dist.notices.is_some() => notices_cmd(dist, rest),
        Some("-h" | "--help") | None => {
            println!("{}", usage(dist));
            Ok(())
        }
        Some(name) => match dist.commands.iter().find(|t| t.name == name) {
            Some(task) => (task.run)(rest),
            None => Err(format!("unknown command {name}\n\n{}", usage(dist))),
        },
    }
}

/// The usage text.
pub fn usage(dist: &Dist) -> String {
    let env = dist.spec.env;
    let mut s = String::from(
        "Usage:
  cargo xtask dist [--no-installer]
      Build the release installer for this platform in target/dist/ from the
      files staged in target/dist/<name>/. Windows: <name>-setup.exe (Inno
      Setup 6, platform/windows/installer.iss); macOS: <name>.dmg (the app
      from platform/macos/bundle.sh, Apple silicon only)",
    );
    if !dist.linux.is_empty() {
        s.push_str("; Linux: <name>.tar.gz");
    }
    s.push_str(".\n      --no-installer stops after staging.\n");
    if dist.notices.is_some() {
        s.push_str(
            "  cargo xtask notices [-o <file>] [--target <triple>]...
      Write the third-party notices (default: target/dist/THIRD-PARTY-NOTICES.txt
      for this platform).\n",
        );
    }
    for task in dist.commands {
        s.push_str(task.usage.trim_end());
        s.push('\n');
    }
    s.push_str(&format!(
        "
The build sets {env}_DIST, so the app looks for updates.

Environment (dist):
  ISCC             Windows: path of Inno Setup's ISCC.exe (default: found in
                   the usual install folders or on PATH)
  {env}_SIGN
                   Windows: command that signs one file, run on each exe and DLL
                   and on the installer with the file appended, e.g.
                   signtool sign /fd SHA256 /sha1 <thumbprint> /tr <url> /td SHA256
  SIGN_IDENTITY    macOS: codesign identity (default ad hoc), see bundle.sh
  APPLE_ID, APPLE_TEAM_ID, APPLE_APP_SPECIFIC_PASSWORD
                   macOS: with a Developer ID identity, Apple notarizes the
                   app and the disk image, and the ticket is stapled to both"
    ));
    s
}

/// What a platform build hands to staging: the package name, the Rust
/// targets it was built for, and the files to copy in (from, path in the
/// package).
struct Build {
    name: String,
    targets: Vec<String>,
    files: Vec<(PathBuf, PathBuf)>,
}

fn dist(dist: &Dist, args: &[String]) -> Result<(), String> {
    let mut no_installer = false;
    for a in args {
        match a.as_str() {
            "--no-installer" => no_installer = true,
            other => return Err(format!("unknown option {other}\n\n{}", usage(dist))),
        }
    }
    let platform = Platform::current().ok_or("dist supports Windows, macOS and Linux")?;
    let version = dist.spec.version;
    let out = dist.root.join("target").join("dist");

    let build = match platform {
        Platform::WindowsX64 | Platform::WindowsArm64 => build_windows(dist, platform)?,
        Platform::MacosArm64 => build_macos(dist, platform)?,
        Platform::LinuxX64 | Platform::LinuxArm64 => {
            if dist.linux.is_empty() {
                return Err(format!("{} has no Linux release", dist.title));
            }
            build_linux(dist, platform)?
        }
    };

    // Stage: target/dist/<name>/ holds everything that goes in the installer.
    let stage = out.join(&build.name);
    if stage.exists() {
        std::fs::remove_dir_all(&stage).map_err(|e| format!("{}: {e}", stage.display()))?;
    }
    std::fs::create_dir_all(&stage).map_err(|e| format!("{}: {e}", stage.display()))?;
    for (from, to) in &build.files {
        if let Some(parent) = stage.join(to).parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        copy_tree(from, &stage.join(to))?;
    }
    let readme = match platform {
        Platform::WindowsX64 | Platform::WindowsArm64 => "platform/windows/README.txt",
        Platform::MacosArm64 => "platform/macos/README.txt",
        Platform::LinuxX64 | Platform::LinuxArm64 => "platform/linux/README.txt",
    };
    let text =
        std::fs::read_to_string(dist.root.join(readme)).map_err(|e| format!("{readme}: {e}"))?;
    write_text(
        &stage.join("README.txt"),
        &text.replace("@VERSION@", version),
    )?;
    for (file, staged) in dist.licenses {
        let text =
            std::fs::read_to_string(dist.root.join(file)).map_err(|e| format!("{file}: {e}"))?;
        write_text(&stage.join(staged), &text)?;
    }
    if dist.notices.is_some() {
        write_notices(dist, &build.targets, &stage.join("THIRD-PARTY-NOTICES.txt"))?;
    }
    if cfg!(windows) {
        for file in dist.windows {
            sign_windows(dist, &stage.join(file))?;
        }
    }
    list_stage(&stage)?;

    if no_installer {
        return Ok(());
    }
    let installer = match platform {
        Platform::WindowsX64 | Platform::WindowsArm64 => windows_installer(dist, &stage, &out)?,
        Platform::MacosArm64 => macos_dmg(dist, &stage, &out)?,
        Platform::LinuxX64 | Platform::LinuxArm64 => linux_tarball(&stage, &out)?,
    };
    let expected = dist.spec.asset_name(version, platform);
    if installer.file_name().and_then(|n| n.to_str()) != Some(expected.as_str()) {
        return Err(format!(
            "made {}, but the updater looks for {expected}",
            installer.display()
        ));
    }
    let size = std::fs::metadata(&installer).map(|m| m.len()).unwrap_or(0);
    println!("\n{}: {:.1} MB", installer.display(), size as f64 / 1e6);
    Ok(())
}

/// The cargo that runs us.
pub fn cargo() -> String {
    std::env::var("CARGO").unwrap_or_else(|_| "cargo".into())
}

/// The Rust target this machine builds for by default.
pub fn host_target() -> Result<String, String> {
    let out = Command::new("rustc")
        .arg("-vV")
        .output()
        .map_err(|e| format!("rustc -vV: {e}"))?;
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .find_map(|l| l.strip_prefix("host: ").map(str::to_string))
        .ok_or_else(|| "rustc -vV printed no host".into())
}

/// Runs a command, printing it first.
pub fn run_command(cmd: &mut Command) -> Result<(), String> {
    println!("> {cmd:?}");
    let status = cmd
        .status()
        .map_err(|e| format!("cannot run {:?}: {e}", cmd.get_program()))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{:?} failed: {status}", cmd.get_program()))
    }
}

fn file_name(path: &Path) -> Result<&str, String> {
    path.file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| format!("no file name in {}", path.display()))
}

/// Release build folder, apart from `target/release`, so a running copy of
/// the app does not block the build.
fn build_dir(dist: &Dist) -> PathBuf {
    dist.root.join("target").join("dist").join("build")
}

/// `cargo build --release` of the app's packages, with `<env>_DIST` set.
fn cargo_build(dist: &Dist) -> Result<PathBuf, String> {
    let target_dir = build_dir(dist);
    let mut cmd = Command::new(cargo());
    cmd.current_dir(dist.root)
        .env(dist.spec.var("DIST"), "1")
        .args(["build", "--release", "--locked"]);
    for p in dist.packages {
        cmd.args(["-p", p]);
    }
    cmd.arg("--target-dir").arg(&target_dir);
    run_command(&mut cmd)?;
    Ok(target_dir.join("release"))
}

fn build_windows(dist: &Dist, platform: Platform) -> Result<Build, String> {
    let release = cargo_build(dist)?;
    Ok(Build {
        name: dist.spec.package_name(dist.spec.version, platform),
        targets: vec![host_target()?],
        files: dist
            .windows
            .iter()
            .map(|f| (release.join(f), PathBuf::from(f)))
            .collect(),
    })
}

fn build_linux(dist: &Dist, platform: Platform) -> Result<Build, String> {
    let release = cargo_build(dist)?;
    let mut files: Vec<(PathBuf, PathBuf)> = dist
        .linux
        .iter()
        .map(|f| (release.join(f), PathBuf::from(f)))
        .collect();
    for (from, to) in dist.linux_files {
        files.push((dist.root.join(from), PathBuf::from(to)));
    }
    if !files.iter().any(|(_, to)| to == Path::new("install.sh")) {
        return Err("the Linux package needs an install.sh (linux_files)".into());
    }
    Ok(Build {
        name: dist.spec.package_name(dist.spec.version, platform),
        targets: vec![host_target()?],
        files,
    })
}

/// The app from `platform/macos/bundle.sh`, notarized when it can be.
fn build_macos(dist: &Dist, platform: Platform) -> Result<Build, String> {
    run_command(
        Command::new(dist.root.join("platform/macos/bundle.sh"))
            .current_dir(dist.root)
            .env(dist.spec.var("DIST"), "1"),
    )?;
    let app = dist.root.join("target/macos").join(dist.spec.bundle);
    if !app.join("Contents/Info.plist").is_file() {
        return Err(format!("bundle.sh did not make {}", app.display()));
    }
    if notary().is_some() {
        // Apple takes a zip of an app, not the app itself.
        let zip = app.with_extension("notarize.zip");
        run_command(
            Command::new("ditto")
                .args(["-c", "-k", "--keepParent"])
                .arg(&app)
                .arg(&zip),
        )?;
        notarize(&zip)?;
        std::fs::remove_file(&zip).map_err(|e| format!("{}: {e}", zip.display()))?;
        staple(&app)?;
    }
    Ok(Build {
        name: dist.spec.package_name(dist.spec.version, platform),
        targets: vec!["aarch64-apple-darwin".into()],
        files: vec![(app, PathBuf::from(dist.spec.bundle))],
    })
}

/// Runs `$<env>_SIGN <file>`, if set.
fn sign_windows(dist: &Dist, file: &Path) -> Result<(), String> {
    let var = dist.spec.var("SIGN");
    let Ok(sign) = std::env::var(&var) else {
        return Ok(());
    };
    let mut parts = sign.split_whitespace();
    let program = parts.next().ok_or(format!("{var} is empty"))?;
    run_command(Command::new(program).args(parts).arg(file))
}

/// Compiles the Inno Setup installer from the staged (and signed) files:
/// `target/dist/<name>-setup.exe`.
fn windows_installer(dist: &Dist, stage: &Path, out: &Path) -> Result<PathBuf, String> {
    let iscc = find_iscc().ok_or(
        "Inno Setup 6 (ISCC.exe) not found: install it (winget install JRSoftware.InnoSetup), \
         set ISCC to its path, or pass --no-installer",
    )?;
    let version = dist.spec.version;
    let name = format!("{}-setup", file_name(stage)?);
    run_command(
        Command::new(&iscc)
            .arg("/Q")
            .arg(format!("/DVersion={version}"))
            .arg(format!("/DFileVersion={}", file_version(version)))
            .arg(format!("/DSource={}", stage.display()))
            .arg(format!("/DOutputDir={}", out.display()))
            .arg(format!("/DOutputName={name}"))
            .arg(dist.root.join("platform/windows/installer.iss")),
    )?;
    let setup = out.join(format!("{name}.exe"));
    sign_windows(dist, &setup)?;
    Ok(setup)
}

/// Windows file versions are numbers only: 0.3.0-beta.1 is 0.3.0.
fn file_version(version: &str) -> &str {
    version.split(['-', '+']).next().unwrap_or(version)
}

/// `ISCC.exe` from `$ISCC`, the usual install folders or `PATH`.
fn find_iscc() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("ISCC") {
        return Some(p.into());
    }
    let installed = ["ProgramFiles(x86)", "ProgramFiles"]
        .into_iter()
        .filter_map(|v| std::env::var_os(v).map(PathBuf::from))
        .chain(std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Programs")))
        .map(|d| d.join("Inno Setup 6"));
    let on_path = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect::<Vec<_>>())
        .unwrap_or_default();
    installed
        .chain(on_path)
        .map(|d| d.join("ISCC.exe"))
        .find(|p| p.is_file())
}

/// Makes `target/dist/<name>.dmg`: the staged files plus a link to
/// /Applications to drag the app onto.
#[cfg(unix)]
fn macos_dmg(dist: &Dist, stage: &Path, out: &Path) -> Result<PathBuf, String> {
    let name = file_name(stage)?;
    let folder = out.join(format!("{name}-dmg"));
    if folder.exists() {
        std::fs::remove_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    }
    copy_tree(stage, &folder)?;
    std::os::unix::fs::symlink("/Applications", folder.join("Applications"))
        .map_err(|e| format!("Applications link: {e}"))?;
    let dmg = out.join(format!("{name}.dmg"));
    run_command(
        Command::new("hdiutil")
            .args(["create", "-volname"])
            .arg(format!("{} {}", dist.title, dist.spec.version))
            .arg("-srcfolder")
            .arg(&folder)
            .args(["-fs", "HFS+", "-format", "UDZO", "-ov"])
            .arg(&dmg),
    )?;
    if let Some(identity) = developer_id() {
        run_command(
            Command::new("codesign")
                .args(["--sign", &identity, "--timestamp"])
                .arg(&dmg),
        )?;
    }
    run_command(Command::new("hdiutil").arg("verify").arg(&dmg))?;
    if notary().is_some() {
        notarize(&dmg)?;
        staple(&dmg)?;
    }
    std::fs::remove_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    Ok(dmg)
}

#[cfg(not(unix))]
fn macos_dmg(_: &Dist, _: &Path, _: &Path) -> Result<PathBuf, String> {
    Err("a disk image needs macOS".into())
}

/// Packs the staged folder into `target/dist/<name>.tar.gz`, keeping the
/// folder as its top level (`install.sh` and the updater expect that).
fn linux_tarball(stage: &Path, out: &Path) -> Result<PathBuf, String> {
    let name = file_name(stage)?;
    let tarball = out.join(format!("{name}.tar.gz"));
    run_command(
        Command::new("tar")
            .arg("-czf")
            .arg(&tarball)
            .args(["--owner=0", "--group=0", "-C"])
            .arg(out)
            .arg(name),
    )?;
    Ok(tarball)
}

/// `SIGN_IDENTITY` when it is a Developer ID: the only identity that
/// Gatekeeper accepts on a disk image and that Apple notarizes.
fn developer_id() -> Option<String> {
    std::env::var("SIGN_IDENTITY")
        .ok()
        .filter(|i| i.starts_with("Developer ID"))
}

/// Apple's notary service account, from the environment, when the app is
/// signed with a Developer ID.
fn notary() -> Option<[String; 3]> {
    developer_id()?;
    let var = |name| std::env::var(name).ok().filter(|v: &String| !v.is_empty());
    Some([
        var("APPLE_ID")?,
        var("APPLE_TEAM_ID")?,
        var("APPLE_APP_SPECIFIC_PASSWORD")?,
    ])
}

/// Sends `file` to Apple's notary service and waits for its verdict,
/// usually a few minutes. On a refusal, prints Apple's log of why.
fn notarize(file: &Path) -> Result<(), String> {
    let [id, team, password] = notary().ok_or("no notary account")?;
    let account = |cmd: &mut Command| {
        cmd.args([
            "--apple-id",
            &id,
            "--team-id",
            &team,
            "--password",
            &password,
        ]);
    };
    println!("> notarytool submit {} --wait", file.display());
    let mut submit = Command::new("xcrun");
    submit.args(["notarytool", "submit"]).arg(file);
    account(&mut submit);
    let output = submit
        .args(["--wait", "--output-format", "plist"])
        .output()
        .map_err(|e| format!("cannot run notarytool: {e}"))?;
    let report = String::from_utf8_lossy(&output.stdout);
    let status = plist_string(&report, "status").unwrap_or_default();
    println!("{}: {status}", file.display());
    if output.status.success() && status == "Accepted" {
        return Ok(());
    }
    eprintln!("{}", String::from_utf8_lossy(&output.stderr));
    if let Some(submission) = plist_string(&report, "id") {
        let mut log = Command::new("xcrun");
        log.args(["notarytool", "log", &submission]);
        account(&mut log);
        let _ = log.status();
    }
    Err(format!(
        "Apple did not notarize {}: {status}",
        file.display()
    ))
}

/// The string value of `key` in a plist.
fn plist_string(plist: &str, key: &str) -> Option<String> {
    let after = plist.split(&format!("<key>{key}</key>")).nth(1)?;
    let value = after.split("<string>").nth(1)?.split("</string>").next()?;
    Some(value.to_string())
}

/// Attaches the notarization ticket, so Gatekeeper accepts the file
/// without asking Apple.
fn staple(file: &Path) -> Result<(), String> {
    run_command(Command::new("xcrun").args(["stapler", "staple"]).arg(file))?;
    run_command(
        Command::new("xcrun")
            .args(["stapler", "validate"])
            .arg(file),
    )
}

/// Writes a text file; Windows users get CRLF line endings.
pub fn write_text(path: &Path, text: &str) -> Result<(), String> {
    let text = if cfg!(windows) {
        text.replace("\r\n", "\n").replace('\n', "\r\n")
    } else {
        text.to_string()
    };
    std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

/// Copies a file, or a folder with everything in it. Symlinks (inside an app
/// bundle) are copied as links.
pub fn copy_tree(from: &Path, to: &Path) -> Result<(), String> {
    let meta = std::fs::symlink_metadata(from).map_err(|e| format!("{}: {e}", from.display()))?;
    #[cfg(unix)]
    if meta.file_type().is_symlink() {
        let target = std::fs::read_link(from).map_err(|e| e.to_string())?;
        return std::os::unix::fs::symlink(target, to).map_err(|e| e.to_string());
    }
    if meta.is_dir() {
        std::fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
        for entry in std::fs::read_dir(from).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            copy_tree(&entry.path(), &to.join(entry.file_name()))?;
        }
        Ok(())
    } else {
        std::fs::copy(from, to)
            .map(|_| ())
            .map_err(|e| format!("{} -> {}: {e}", from.display(), to.display()))
    }
}

/// Prints the staged files and their sizes.
fn list_stage(stage: &Path) -> Result<(), String> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<(String, u64)>) -> Result<(), String> {
        for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
            let path = entry.map_err(|e| e.to_string())?.path();
            if path.is_dir() {
                walk(base, &path, out)?;
            } else {
                let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                let rel = path.strip_prefix(base).unwrap_or(&path);
                out.push((rel.display().to_string(), size));
            }
        }
        Ok(())
    }
    let mut files = Vec::new();
    walk(stage, stage, &mut files)?;
    files.sort();
    println!("\n{}:", stage.display());
    for (name, size) in files {
        println!("  {name:<60} {:>10.1} KB", size as f64 / 1e3);
    }
    Ok(())
}

/// `cargo xtask notices [-o <file>] [--target <triple>]...`
fn notices_cmd(dist: &Dist, args: &[String]) -> Result<(), String> {
    let mut out = dist.root.join("target/dist/THIRD-PARTY-NOTICES.txt");
    let mut targets = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-o" => out = PathBuf::from(it.next().ok_or("-o needs a file")?),
            "--target" => targets.push(it.next().ok_or("--target needs a triple")?.clone()),
            other => return Err(format!("unknown option {other}\n\n{}", usage(dist))),
        }
    }
    if targets.is_empty() {
        targets.push(host_target()?);
    }
    let text = write_notices(dist, &targets, &out)?;
    println!("wrote {} ({} lines)", out.display(), text.lines().count());
    Ok(())
}

fn write_notices(dist: &Dist, targets: &[String], out: &Path) -> Result<String, String> {
    let config = dist.notices.ok_or("this app has no third-party notices")?;
    let packages = notices::packages(dist.root, config.shipped, targets)?;
    let extras = match config.extras {
        Some(extras) => extras(dist.root, &packages)?,
        None => Vec::new(),
    };
    let text = notices::render(dist.title, &packages, &extras)?;
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    write_text(out, &text)?;
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPEC: AppSpec = dg_update::app_spec! {
        name: "dgtest",
        env: "DGTEST",
        bundle: "dgtest.app",
        inno_app_id: "{00000000-0000-0000-0000-000000000000}",
    };

    fn hello(_: &[String]) -> Result<(), String> {
        Err("hello ran".into())
    }

    fn sample(root: &Path) -> Dist<'_> {
        Dist {
            spec: SPEC,
            title: "Dg Test",
            root,
            packages: &["dgtest"],
            windows: &["dgtest.exe"],
            linux: &[],
            linux_files: &[],
            licenses: &[],
            notices: None,
            commands: &[Task {
                name: "hello",
                usage: "  cargo xtask hello\n      Say hello.",
                run: hello,
            }],
        }
    }

    #[test]
    fn the_usage_names_the_apps_variables_and_commands() {
        let dist = sample(Path::new("."));
        let text = usage(&dist);
        assert!(text.contains("DGTEST_DIST"));
        assert!(text.contains("DGTEST_SIGN"));
        assert!(text.contains("cargo xtask hello"));
        assert!(!text.contains("tar.gz"), "no Linux release");
        assert!(!text.contains("xtask notices"));
    }

    #[test]
    fn app_commands_run_and_unknown_ones_fail() {
        let dist = sample(Path::new("."));
        assert_eq!(run(&dist, &["hello".into()]), Err("hello ran".into()));
        let e = run(&dist, &["notices".into()]).unwrap_err();
        assert!(e.starts_with("unknown command notices"), "{e}");
        assert!(run(&dist, &["dist".into(), "--bad".into()]).is_err());
    }

    #[test]
    fn windows_file_versions_drop_the_prerelease() {
        assert_eq!(file_version("0.3.0-beta.1"), "0.3.0");
        assert_eq!(file_version("1.2.3+build"), "1.2.3");
        assert_eq!(file_version("1.2.3"), "1.2.3");
    }

    #[test]
    fn notarytool_reports_are_read() {
        let plist = "<dict><key>id</key><string>abc-123</string>\
                     <key>status</key><string>Accepted</string></dict>";
        assert_eq!(plist_string(plist, "status").as_deref(), Some("Accepted"));
        assert_eq!(plist_string(plist, "id").as_deref(), Some("abc-123"));
        assert_eq!(plist_string(plist, "message"), None);
    }

    #[test]
    fn folders_are_copied_with_their_contents() {
        let dir = tempfile::tempdir().unwrap();
        let from = dir.path().join("a");
        std::fs::create_dir_all(from.join("b")).unwrap();
        std::fs::write(from.join("b/c.txt"), "c").unwrap();
        copy_tree(&from, &dir.path().join("copy")).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.path().join("copy/b/c.txt")).unwrap(),
            "c"
        );
    }

    /// The notices of this workspace's own dependencies: a real `cargo
    /// metadata` run.
    #[test]
    fn notices_list_the_shipped_crates_dependencies() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let packages = notices::packages(&root, &["dg-update"], &[host_target().unwrap()]).unwrap();
        let names: Vec<&str> = packages.iter().map(|p| p.name.as_str()).collect();
        assert!(names.contains(&"semver"), "{names:?}");
        assert!(
            !names.contains(&"dg-update"),
            "workspace crates are left out"
        );
        assert!(
            !names.contains(&"tempfile"),
            "dev-dependencies are left out"
        );
        let text = notices::render("Dg Test", &packages, &[]).unwrap();
        assert!(text.starts_with("Dg Test: third-party notices"));
        assert!(text.contains("semver "));
    }
}
