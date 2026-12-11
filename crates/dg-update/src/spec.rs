//! What an app is called and how its releases are packaged. Shared by the
//! updater and the packaging tool (`dg-dist`), so the file names one writes
//! are the names the other looks for.

use std::time::Duration;

/// An app that updates itself from its GitHub releases. Build it with
/// [`app_spec!`](crate::app_spec) in the app's own crate, so the repository,
/// version and build flag are the app's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppSpec {
    /// Prefix of the release files: `<name>-<version>-windows-x64-setup.exe`.
    /// Also the program's name in the Linux install folder.
    pub name: &'static str,
    /// `owner/name` of the GitHub repository.
    pub repo: &'static str,
    /// The version this build is.
    pub version: &'static str,
    /// Prefix of the app's environment variables: `<env>_DIST`,
    /// `<env>_CHECK_UPDATES`, `<env>_FAKE_VERSION`, `<env>_SIGN`.
    pub env: &'static str,
    /// Built by `cargo xtask dist`, which sets `<env>_DIST`.
    pub dist: bool,
    /// The app bundle at the root of the macOS disk image: `grit.app`.
    pub bundle: &'static str,
    /// The Inno Setup `AppId`, with single braces:
    /// `{351F3F1B-F46E-4422-96C7-53A0D42D3C03}`.
    pub inno_app_id: &'static str,
    /// Whether the Windows installer lets the user install for just them or
    /// for all users. Then an update passes `/CURRENTUSER` or `/ALLUSERS`
    /// to keep the same choice. An installer that always needs an
    /// administrator ignores them, so set this to `false` for one.
    pub install_scopes: bool,
    /// Release file suffixes still accepted on this platform, after the
    /// current one: `-macos-universal.dmg` from before Apple-silicon-only
    /// builds. The updater uses them only for the platform they name.
    pub legacy_suffixes: &'static [&'static str],
    /// How often a program that keeps running checks again. `None`: only at
    /// start and when the user asks.
    pub recheck: Option<Duration>,
}

/// How often a running app checks again, unless its spec says otherwise.
pub const DEFAULT_RECHECK: Duration = Duration::from_secs(6 * 60 * 60);

/// Builds an [`AppSpec`] from the calling crate's package: `repo` from
/// `CARGO_PKG_REPOSITORY`, `version` from `CARGO_PKG_VERSION`, and `dist`
/// from `<env>_DIST` at build time. Optional fields: `install_scopes`
/// (default `true`), `legacy_suffixes` (default none) and `recheck`
/// (default [`DEFAULT_RECHECK`]).
///
/// ```
/// pub const SPEC: dg_update::AppSpec = dg_update::app_spec! {
///     name: "grit",
///     env: "GRIT",
///     bundle: "grit.app",
///     inno_app_id: "{351F3F1B-F46E-4422-96C7-53A0D42D3C03}",
///     legacy_suffixes: &["-macos-universal.dmg"],
/// };
/// assert_eq!(SPEC.repo, "directivegames/dg-app-kit");
/// ```
#[macro_export]
macro_rules! app_spec {
    (
        name: $name:expr,
        env: $env:literal,
        bundle: $bundle:expr,
        inno_app_id: $id:expr
        $(, install_scopes: $scopes:expr)?
        $(, legacy_suffixes: $legacy:expr)?
        $(, recheck: $recheck:expr)?
        $(,)?
    ) => {
        $crate::AppSpec {
            name: $name,
            repo: $crate::repo_from_url(env!("CARGO_PKG_REPOSITORY")),
            version: env!("CARGO_PKG_VERSION"),
            env: $env,
            dist: option_env!(concat!($env, "_DIST")).is_some(),
            bundle: $bundle,
            inno_app_id: $id,
            install_scopes: $crate::__or!($($scopes)?, true),
            legacy_suffixes: $crate::__or!($($legacy)?, &[]),
            recheck: $crate::__or!($($recheck)?, Some($crate::DEFAULT_RECHECK)),
        }
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __or {
    (, $default:expr) => {
        $default
    };
    ($value:expr, $default:expr) => {
        $value
    };
}

/// `owner/name` from `https://github.com/owner/name`.
pub const fn repo_from_url(url: &'static str) -> &'static str {
    const PREFIX: &[u8] = b"https://github.com/";
    let bytes = url.as_bytes();
    let mut start = 0;
    if bytes.len() > PREFIX.len() {
        let mut i = 0;
        let mut same = true;
        while i < PREFIX.len() {
            if bytes[i] != PREFIX[i] {
                same = false;
            }
            i += 1;
        }
        if same {
            start = PREFIX.len();
        }
    }
    let mut end = bytes.len();
    while end > start && bytes[end - 1] == b'/' {
        end -= 1;
    }
    if end > start + 4
        && bytes[end - 4] == b'.'
        && bytes[end - 3] == b'g'
        && bytes[end - 2] == b'i'
        && bytes[end - 1] == b't'
    {
        end -= 4;
    }
    let (_, rest) = bytes.split_at(start);
    let (repo, _) = rest.split_at(end - start);
    match std::str::from_utf8(repo) {
        Ok(repo) => repo,
        Err(_) => panic!("CARGO_PKG_REPOSITORY is not UTF-8"),
    }
}

/// An operating system and processor that releases are built for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Platform {
    /// Windows on x64.
    WindowsX64,
    /// Windows on Arm.
    WindowsArm64,
    /// macOS on Apple silicon.
    MacosArm64,
    /// Linux on x64.
    LinuxX64,
    /// Linux on Arm.
    LinuxArm64,
}

impl Platform {
    /// The platform this code was compiled for, if releases exist for it.
    pub const fn current() -> Option<Platform> {
        if cfg!(all(windows, target_arch = "x86_64")) {
            Some(Platform::WindowsX64)
        } else if cfg!(all(windows, target_arch = "aarch64")) {
            Some(Platform::WindowsArm64)
        } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
            Some(Platform::MacosArm64)
        } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            Some(Platform::LinuxX64)
        } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
            Some(Platform::LinuxArm64)
        } else {
            None
        }
    }

    /// `windows-x64`, `macos-arm64`, …: the middle of the release names.
    pub const fn slug(self) -> &'static str {
        match self {
            Platform::WindowsX64 => "windows-x64",
            Platform::WindowsArm64 => "windows-arm64",
            Platform::MacosArm64 => "macos-arm64",
            Platform::LinuxX64 => "linux-x64",
            Platform::LinuxArm64 => "linux-arm64",
        }
    }

    /// What follows the folder name in the release file: `-setup.exe`,
    /// `.dmg` or `.tar.gz`.
    pub const fn installer_ext(self) -> &'static str {
        match self {
            Platform::WindowsX64 | Platform::WindowsArm64 => "-setup.exe",
            Platform::MacosArm64 => ".dmg",
            Platform::LinuxX64 | Platform::LinuxArm64 => ".tar.gz",
        }
    }

    fn os(self) -> &'static str {
        match self {
            Platform::WindowsX64 | Platform::WindowsArm64 => "windows",
            Platform::MacosArm64 => "macos",
            Platform::LinuxX64 | Platform::LinuxArm64 => "linux",
        }
    }
}

impl AppSpec {
    /// The folder the packaging tool stages a release in, and the release
    /// file's name without [`Platform::installer_ext`]:
    /// `grit-1.2.0-windows-x64`.
    pub fn package_name(&self, version: &str, platform: Platform) -> String {
        format!("{}-{version}-{}", self.name, platform.slug())
    }

    /// The release file for `platform`: `grit-1.2.0-windows-x64-setup.exe`.
    pub fn asset_name(&self, version: &str, platform: Platform) -> String {
        self.package_name(version, platform) + platform.installer_ext()
    }

    /// The release file suffixes the updater accepts on `platform`, best
    /// first: the current one, then the legacy ones for the same system.
    pub fn asset_suffixes(&self, platform: Platform) -> Vec<String> {
        let current = format!("-{}{}", platform.slug(), platform.installer_ext());
        let os = format!("-{}-", platform.os());
        std::iter::once(current)
            .chain(
                self.legacy_suffixes
                    .iter()
                    .filter(|s| s.starts_with(&os))
                    .map(|s| s.to_string()),
            )
            .collect()
    }

    /// The registry key Inno Setup writes for this app, under
    /// `HKCU` or `HKLM`.
    pub fn inno_uninstall_key(&self) -> String {
        format!(
            r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{}_is1",
            self.inno_app_id
        )
    }

    /// The name of one of the app's environment variables: `GRIT_DIST`.
    pub fn var(&self, suffix: &str) -> String {
        format!("{}_{suffix}", self.env)
    }

    /// Whether this build looks for updates: only `cargo xtask dist` builds
    /// (a local `--release` build is still a development build), unless
    /// `<env>_CHECK_UPDATES` is set.
    pub fn checks_enabled(&self) -> bool {
        self.checks_enabled_with(std::env::var_os(self.var("CHECK_UPDATES")).is_some())
    }

    fn checks_enabled_with(&self, asked: bool) -> bool {
        (self.dist || asked) && Platform::current().is_some() && !cfg!(target_arch = "wasm32")
    }
}

#[cfg(test)]
#[allow(clippy::assertions_on_constants)]
mod tests {
    use super::*;

    const SPEC: AppSpec = crate::app_spec! {
        name: "grit",
        env: "DG_UPDATE_TEST",
        bundle: "grit.app",
        inno_app_id: "{351F3F1B-F46E-4422-96C7-53A0D42D3C03}",
        legacy_suffixes: &["-macos-universal.dmg"],
    };

    #[test]
    fn the_macro_reads_the_calling_package() {
        assert_eq!(SPEC.repo, "directivegames/dg-app-kit");
        assert_eq!(SPEC.version, env!("CARGO_PKG_VERSION"));
        assert!(!SPEC.dist);
        assert!(SPEC.install_scopes);
        assert_eq!(SPEC.recheck, Some(DEFAULT_RECHECK));
    }

    #[test]
    fn optional_fields_can_be_set() {
        const PERISCOPE: AppSpec = crate::app_spec! {
            name: "periscope",
            env: "PERISCOPE",
            bundle: "periscope.app",
            inno_app_id: "{6B0E8F43-2C5D-4E1A-9F37-8D2A5C41B7E9}",
            install_scopes: false,
            recheck: None,
        };
        assert!(!PERISCOPE.install_scopes);
        assert_eq!(PERISCOPE.recheck, None);
        assert!(PERISCOPE.legacy_suffixes.is_empty());
    }

    #[test]
    fn development_builds_do_not_check_unless_asked() {
        let supported = Platform::current().is_some();
        assert!(!SPEC.checks_enabled_with(false));
        assert_eq!(SPEC.checks_enabled_with(true), supported);
        let dist = AppSpec { dist: true, ..SPEC };
        assert_eq!(dist.checks_enabled_with(false), supported);
    }

    #[test]
    fn repositories_are_read_from_their_url() {
        assert_eq!(repo_from_url("https://github.com/o/r"), "o/r");
        assert_eq!(repo_from_url("https://github.com/o/r/"), "o/r");
        assert_eq!(repo_from_url("https://github.com/o/r.git"), "o/r");
        assert_eq!(repo_from_url("o/r"), "o/r");
    }

    #[test]
    fn release_names_match_the_existing_releases() {
        assert_eq!(
            SPEC.asset_name("0.7.19", Platform::WindowsX64),
            "grit-0.7.19-windows-x64-setup.exe"
        );
        assert_eq!(
            SPEC.asset_name("0.7.19", Platform::MacosArm64),
            "grit-0.7.19-macos-arm64.dmg"
        );
        let mv = AppSpec {
            name: "ModelViewer",
            ..SPEC
        };
        assert_eq!(
            mv.asset_name("0.9.1", Platform::LinuxX64),
            "ModelViewer-0.9.1-linux-x64.tar.gz"
        );
        assert_eq!(
            SPEC.inno_uninstall_key(),
            r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{351F3F1B-F46E-4422-96C7-53A0D42D3C03}_is1"
        );
    }

    #[test]
    fn legacy_suffixes_apply_only_to_their_own_system() {
        assert_eq!(
            SPEC.asset_suffixes(Platform::MacosArm64),
            ["-macos-arm64.dmg", "-macos-universal.dmg"]
        );
        assert_eq!(
            SPEC.asset_suffixes(Platform::WindowsX64),
            ["-windows-x64-setup.exe"]
        );
    }
}
