//! The update offer that every app shows the same way: what to say and
//! which buttons to show at each step, and the threads that check, download
//! and install.
//!
//! An app makes one [`Updater`] with a `notify` callback that redraws it,
//! and draws [`Updater::line`] where it shows updates (its status bar, say).
//! A click on one of the line's [`Action`]s goes to [`Updater::run`].
//!
//! [`Line`], [`Action`], [`Tone`] and [`Next`] are plain data, there on
//! wasm32 and without the `client` feature too, so a UI shared with a web
//! version can draw a line; the [`Updater`] needs the `client` feature.
//!
//! The rules:
//!
//! - Builds that check ([`AppSpec::checks_enabled`](crate::AppSpec::checks_enabled)) check at start and
//!   every [`AppSpec::recheck`](crate::AppSpec::recheck) after, without showing that they do. A check
//!   that fails, or finds nothing newer, stays quiet: no network is normal.
//! - A check the user asks for shows that it is checking, and what it found:
//!   the latest version (for a few seconds), or why it failed.
//! - A newer release is offered. Update downloads it, and Restart to update
//!   installs it and starts the new version.
//! - A copy that cannot update itself (a development build, say) offers the
//!   release page instead, with the reason.
//! - An automatic check never replaces a download, a ready update or a
//!   failure on screen.

#[cfg(all(feature = "client", not(target_arch = "wasm32")))]
mod engine;

#[cfg(all(feature = "client", not(target_arch = "wasm32")))]
pub use engine::{State, Updater};

/// A button on the line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Check for updates now.
    Check,
    /// Download the release offered.
    Update,
    /// Open the release's page, for its notes.
    WhatsNew,
    /// Open the release's page, to download it by hand.
    ReleasePage,
    /// Install the downloaded release and start it.
    Restart,
    /// Do again what failed.
    TryAgain,
}

impl Action {
    /// The button's label.
    pub fn label(self) -> &'static str {
        match self {
            Action::Check => "Check for updates",
            Action::Update => "Update",
            Action::WhatsNew => "What's new",
            Action::ReleasePage => "Release page",
            Action::Restart => "Restart to update",
            Action::TryAgain => "Try again",
        }
    }

    /// Whether it is the step the line is waiting for, drawn as the main
    /// button.
    pub fn is_primary(self) -> bool {
        matches!(self, Action::Update | Action::Restart)
    }
}

/// How the line's text looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// Quiet: the version, a check or a download under way.
    Muted,
    /// News: a release to install.
    Normal,
    /// Something failed.
    Danger,
}

/// What to show: a sentence and its buttons, in order.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// The sentence: "Grit 0.9.0 is available".
    pub text: String,
    /// How the sentence looks.
    pub tone: Tone,
    /// Something is under way: show a spinner.
    pub busy: bool,
    /// How far a download is, from 0 to 1.
    pub progress: Option<f32>,
    /// The buttons, in order.
    pub actions: Vec<Action>,
    /// More about the line, for a tooltip: why this copy cannot update
    /// itself.
    pub hint: Option<String>,
}

/// What the app does after [`Updater::run`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Next {
    /// Nothing: the updater carries on and calls `notify`.
    Nothing,
    /// Open this page in the browser.
    Open(String),
    /// Ask the user if needed, then call [`Updater::restart`].
    Restart,
}
