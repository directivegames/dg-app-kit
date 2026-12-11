//! Self-update for desktop apps from their GitHub releases.
//!
//! An app describes itself once with [`app_spec!`]. Then:
//!
//! 1. [`check`] asks GitHub for the latest release. If it is newer, it
//!    picks the installer for this platform.
//! 2. [`locate`] finds the installed copy. Only copies the installer put in
//!    place update themselves; for others the error says what to do.
//! 3. [`download`] downloads the installer and checks it against the
//!    release's `SHA256SUMS.txt`, then saves it.
//! 4. [`install`] or [`relaunch`] installs it later, when nothing is in the
//!    way, after checking its SHA-256 again. On macOS the app bundle is
//!    replaced only then, at restart.
//!
//! [`update_cli`] does all of this for a `--update` command-line flag, and
//! [`Updater`] for an app's window: what the update offer says at each step,
//! the same in every app.
//! Everything blocks, so apps run it on a thread of their own. Only https is
//! used, redirects included. Builds check only when made by `cargo xtask
//! dist` (see [`AppSpec::checks_enabled`]).
//!
//! The release files must be named as [`AppSpec::asset_name`] says, which is
//! what `dg-dist` writes. The Windows installer is an Inno Setup script that
//! honours `/RELAUNCH=yes`; the Linux archive holds an `install.sh` that
//! takes `--prefix` and leaves an `uninstall.sh` beside the program.
//!
//! On wasm32, and without the `client` feature, only [`AppSpec`] and
//! [`Platform`] are here.

mod spec;

pub use spec::{AppSpec, DEFAULT_RECHECK, Platform, repo_from_url};

macro_rules! client {
    ($($item:item)*) => {
        $(#[cfg(all(feature = "client", not(target_arch = "wasm32")))] $item)*
    };
}

client! {
    mod client;
    mod error;
    pub mod github;
    mod install;
    pub mod updater;

    pub use client::{check, download, update_cli, user_downloads};
    pub use error::Error;
    pub use github::{Asset, Release};
    pub use install::{
        Install, Scope, Setup, Show, Staged, cleanup, install, locate, relaunch, verify,
    };
    pub use semver::Version;
    pub use updater::Updater;
}
