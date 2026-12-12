//! The update offer, as a line for the status bar: the version and Check
//! for updates, then what a check found, the download, and Restart to
//! update. [`dg_update::updater`] decides what it says at each step, so
//! every app says the same.
//!
//! ```ignore
//! let status = cx.new(|cx| UpdateStatus::new(&SPEC, "Grit", cx));
//! // At the left of the status bar:
//! StatusBar::new(status.clone())
//! // The app menu: it checks wherever the focus is.
//! MenuItem::action("Check for Updates…", CheckForUpdates)
//! ```

use std::ffi::OsString;

use dg_update::updater::{Action, Line, Next, Tone};
use dg_update::{AppSpec, Setup, Updater};
use futures::StreamExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex};
use gpui_kit::*;

actions!(
    dg_ui,
    [
        /// Checks for updates now, showing what it found: for the app
        /// menu's "Check for Updates…".
        CheckForUpdates
    ]
);

/// What the app's hook gets when the user clicks Restart to update. Call
/// [`Restart::now`] to go ahead, after asking the user if needed; drop it to
/// cancel.
pub struct Restart {
    updater: Updater,
}

impl Restart {
    /// Installs the update and starts the new version with `args`, then
    /// quits. `setup` says how the Windows setup runs and what it passes
    /// on to the new version. If it fails, the line says why.
    pub fn now(self, setup: &Setup, args: &[OsString], cx: &mut App) {
        if self.updater.restart(setup, args) {
            cx.quit();
        }
    }
}

type RestartHook = Box<dyn Fn(Restart, &mut Window, &mut App)>;

/// The update line. Make it once, with `cx.new`, and put it in the status
/// bar.
pub struct UpdateStatus {
    updater: Updater,
    on_restart: Option<RestartHook>,
    _redraw: Task<()>,
}

impl UpdateStatus {
    /// The update line of the app `spec` describes, called `title` on
    /// screen. Builds that check do so now and every `spec.recheck`. It
    /// handles [`CheckForUpdates`] for the whole app; make one per app.
    pub fn new(spec: &'static AppSpec, title: &str, cx: &mut Context<Self>) -> Self {
        // The updater's threads ask for a redraw through this channel.
        let (tx, mut rx) = futures::channel::mpsc::unbounded::<()>();
        let updater = Updater::new(spec, title, move || {
            let _ = tx.unbounded_send(());
        });
        updater.start();
        // The menu item works wherever the focus is.
        let this = cx.entity().downgrade();
        let app: &mut App = cx;
        app.on_action(move |_: &CheckForUpdates, cx| {
            if let Some(this) = this.upgrade() {
                this.read(cx).check();
            }
        });
        let redraw = cx.spawn(async move |this, cx| {
            while rx.next().await.is_some() {
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    return;
                }
            }
        });
        Self {
            updater,
            on_restart: None,
            _redraw: redraw,
        }
    }

    /// What Restart to update does: ask the user first, or start the new
    /// version with arguments that reopen what is open. Without a hook it
    /// restarts at once, with no arguments.
    pub fn on_restart(mut self, hook: impl Fn(Restart, &mut Window, &mut App) + 'static) -> Self {
        self.on_restart = Some(Box::new(hook));
        self
    }

    /// The updater behind the line.
    pub fn updater(&self) -> &Updater {
        &self.updater
    }

    /// Checks now, as the user asked: the line says what it found.
    pub fn check(&self) {
        self.updater.check();
    }

    fn run(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        match self.updater.run(action) {
            Next::Nothing => {}
            Next::Open(url) => cx.open_url(&url),
            Next::Restart => {
                let restart = Restart {
                    updater: self.updater.clone(),
                };
                match &self.on_restart {
                    Some(hook) => hook(restart, window, cx),
                    None => restart.now(&Setup::default(), &[], cx),
                }
            }
        }
        cx.notify();
    }
}

impl Render for UpdateStatus {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Line {
            text,
            tone,
            busy,
            actions,
            hint,
            ..
        } = self.updater.line();
        let theme = cx.theme();
        let color = match tone {
            Tone::Muted => theme.muted_foreground,
            Tone::Normal => theme.foreground,
            Tone::Danger => theme.danger,
        };
        let mut row = h_flex()
            .id("dg-update-status")
            .min_w_0()
            .gap_2()
            .text_xs()
            .text_color(color);
        if busy {
            row = row.child(Spinner::new().xsmall().color(theme.muted_foreground));
        }
        row = row.child(div().min_w_0().truncate().child(text));
        for action in actions {
            let mut button = Button::new(action.label())
                .label(action.label())
                .xsmall()
                .flex_none()
                .on_click(cx.listener(move |this, _, window, cx| this.run(action, window, cx)));
            button = if action.is_primary() {
                button.primary()
            } else {
                button.ghost()
            };
            if let (Action::ReleasePage, Some(hint)) = (action, &hint) {
                button = button.tooltip(hint.clone());
            }
            row = row.child(button);
        }
        row
    }
}
