//! The update offer for the egui apps, as a line for the status bar: the
//! same as `dg_ui::update` in the GPUI apps. The version and Check for
//! updates, then what a check found, the download, and Restart to update.
//! [`dg_update::updater`] decides what it says at each step, so every app
//! says the same.
//!
//! ```no_run
//! # const SPEC: dg_update::AppSpec = dg_update::app_spec! {
//! #     name: "myapp", env: "MYAPP", bundle: "myapp.app",
//! #     inno_app_id: "{00000000-0000-0000-0000-000000000000}",
//! # };
//! # let ctx = egui::Context::default();
//! use dg_ui::egui_update::{UpdateEvent, UpdateStatus};
//!
//! // Once, at start: it checks now and then every few hours.
//! let updates = UpdateStatus::new(&SPEC, "My App", &ctx);
//! // Every frame, at the left of the status bar:
//! # ctx.run_ui(Default::default(), |ui| {
//! if let Some(UpdateEvent::Restart) = updates.show(ui) {
//!     // Ask about unsaved work first, then:
//!     if updates.restart(&dg_update::Setup::default(), &[]) {
//!         // close the window
//!     }
//! }
//! # }).textures_delta.clear();
//! ```
//!
//! An app that keeps the [`Updater`](dg_update::Updater) itself, or has a
//! web version, draws its line with [`update_line`] alone.

use dg_update::updater::{Action, Line, Tone};
use egui::{
    Button, Label, Rect, RichText, Role, Sense, Spinner, Stroke, TextStyle, TextWrapMode, Ui,
    WidgetInfo, vec2,
};

use crate::egui_theme::{current, mix};

/// Text size, the GPUI apps' `text_xs`.
const SIZE: f32 = 12.0;
/// How wide the bar of a download is.
const PROGRESS: f32 = 120.0;
/// How tall a button is at least: `small` leaves no room around its text.
const BUTTON: f32 = 18.0;
/// The text keeps this much room, however narrow the window.
const MIN_TEXT: f32 = 24.0;

/// Draws `line` from left to right: the spinner, the text, how far a
/// download is, and the buttons. Gives the button clicked, for
/// `Updater::run`. When there is too little room the text is cut short, and
/// the buttons stay.
pub fn update_line(ui: &mut Ui, line: &Line) -> Option<Action> {
    let colors = &current(ui.ctx()).colors;
    let mut clicked = None;
    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        if line.busy {
            ui.add(Spinner::new().size(SIZE).color(colors.muted));
        }
        let color = match line.tone {
            Tone::Muted => colors.muted,
            Tone::Normal => colors.text,
            Tone::Danger => colors.error,
        };
        let after = width_after_text(ui, line);
        ui.scope(|ui| {
            ui.set_max_width((ui.available_width() - after).max(MIN_TEXT));
            // egui shows the whole text in a tooltip when it is cut short.
            ui.add(
                Label::new(RichText::new(&line.text).size(SIZE).color(color))
                    .wrap_mode(TextWrapMode::Truncate),
            );
        });
        if let Some(progress) = line.progress {
            progress_bar(ui, progress);
        }
        for &action in &line.actions {
            let text = RichText::new(action.label()).size(SIZE);
            let button = if action.is_primary() {
                Button::new(text.color(colors.on_primary))
                    .fill(colors.primary)
                    .stroke(Stroke::NONE)
            } else {
                Button::new(text.color(colors.text)).frame_when_inactive(false)
            };
            let mut response = ui.add(
                button
                    .small()
                    .min_size(vec2(0.0, BUTTON))
                    .wrap_mode(TextWrapMode::Extend),
            );
            // Why this copy cannot update itself.
            if let (Action::ReleasePage, Some(hint)) = (action, &line.hint) {
                response = response.on_hover_text(hint);
            }
            if response.clicked() {
                clicked = Some(action);
            }
        }
    });
    clicked
}

/// How far a download is. egui's own bar has a track that is hardly there on
/// some themes' status bars.
fn progress_bar(ui: &mut Ui, progress: f32) {
    let colors = &current(ui.ctx()).colors;
    let progress = progress.clamp(0.0, 1.0);
    let (track, response) = ui.allocate_exact_size(vec2(PROGRESS, 4.0), Sense::hover());
    response.widget_info(|| {
        let mut info = WidgetInfo::new(Role::ProgressIndicator);
        info.value = Some(f64::from(progress * 100.0).floor());
        info
    });
    let behind = mix(colors.status_bar, colors.text, 0.2);
    ui.painter().rect_filled(track, 2.0, behind);
    let done = Rect::from_min_size(track.min, vec2(PROGRESS * progress, track.height()));
    ui.painter().rect_filled(done, 2.0, colors.link);
}

/// The width of what comes after the text, with the gaps before it.
fn width_after_text(ui: &Ui, line: &Line) -> f32 {
    let gap = ui.spacing().item_spacing.x;
    let mut font = TextStyle::Button.resolve(ui.style());
    font.size = SIZE;
    let buttons: f32 = line
        .actions
        .iter()
        .map(|action| {
            let text = ui.painter().layout_no_wrap(
                action.label().into(),
                font.clone(),
                egui::Color32::PLACEHOLDER,
            );
            gap + text.size().x + 2.0 * ui.spacing().button_padding.x
        })
        .sum();
    let progress = line.progress.map_or(0.0, |_| gap + PROGRESS);
    // Rounding must not push the last button out.
    buttons + progress + 1.0
}

#[cfg(not(target_arch = "wasm32"))]
pub use status::{UpdateEvent, UpdateStatus};

#[cfg(not(target_arch = "wasm32"))]
mod status {
    use std::ffi::OsString;

    use dg_update::updater::{Line, Next};
    use dg_update::{AppSpec, Setup, Updater};
    use egui::{Context, Ui};

    /// What an [`UpdateStatus`] tells its app.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum UpdateEvent {
        /// The user clicked Restart to update. Ask about unsaved work if
        /// needed, then call [`UpdateStatus::restart`].
        Restart,
    }

    /// The update line with the updater behind it. Make it once per app, and
    /// call [`UpdateStatus::show`] every frame.
    pub struct UpdateStatus {
        updater: Updater,
    }

    impl UpdateStatus {
        /// The update line of the app `spec` describes, called `title` on
        /// screen. Builds that check do so now and every `spec.recheck`.
        ///
        /// It asks `ctx` for a new frame whenever the line changes. An app
        /// that runs egui without eframe, and draws only when something
        /// happens, must wake its window from
        /// `Context::set_request_repaint_callback`.
        pub fn new(spec: &'static AppSpec, title: &str, ctx: &Context) -> Self {
            let ctx = ctx.clone();
            let updater = Updater::new(spec, title, move || ctx.request_repaint());
            updater.start();
            Self { updater }
        }

        /// The updater behind the line.
        pub fn updater(&self) -> &Updater {
            &self.updater
        }

        /// What the line says now.
        pub fn line(&self) -> Line {
            self.updater.line()
        }

        /// Checks now, as the user asked: the line says what it found. For
        /// the menu's Check for Updates….
        pub fn check(&self) {
            self.updater.check();
        }

        /// Draws the line in `ui`, and does what its buttons say. Only
        /// Restart to update is left to the app.
        pub fn show(&self, ui: &mut Ui) -> Option<UpdateEvent> {
            let action = super::update_line(ui, &self.line())?;
            match self.updater.run(action) {
                Next::Nothing => None,
                Next::Open(url) => {
                    open_page(&url);
                    None
                }
                Next::Restart => Some(UpdateEvent::Restart),
            }
        }

        /// Installs the update and starts the new version with `args`.
        /// `setup` says how the Windows setup runs and what it passes on to
        /// the new version. Returns `true` when the app must quit now; on
        /// `false` the line says what failed.
        pub fn restart(&self, setup: &Setup, args: &[OsString]) -> bool {
            self.updater.restart(setup, args)
        }
    }

    /// Opens the release's page in the user's browser. Not with egui's
    /// `open_url`: without eframe that needs a feature of egui-winit that
    /// brings many crates.
    fn open_page(url: &str) {
        let (program, args): (&str, &[&str]) = if cfg!(windows) {
            ("rundll32", &["url.dll,FileProtocolHandler", url])
        } else if cfg!(target_os = "macos") {
            ("open", &[url])
        } else {
            ("xdg-open", &[url])
        };
        if let Err(e) = std::process::Command::new(program).args(args).spawn() {
            eprintln!("cannot open {url}: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use egui::{Context, Event, Modifiers, PointerButton, Pos2, RawInput, Shape, pos2};

    use super::*;

    fn line(text: &str, actions: Vec<Action>) -> Line {
        Line {
            text: text.into(),
            tone: Tone::Normal,
            busy: false,
            progress: None,
            actions,
            hint: None,
        }
    }

    struct App {
        ctx: Context,
        width: f32,
    }

    impl App {
        fn new(width: f32) -> Self {
            Self {
                ctx: Context::default(),
                width,
            }
        }

        /// Draws `line`: the texts drawn with where they are, and the button
        /// clicked.
        fn frame(&self, line: &Line, events: Vec<Event>) -> (Vec<(String, Rect)>, Option<Action>) {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(self.width, 30.0))),
                events,
                ..Default::default()
            };
            let mut clicked = None;
            let mut out = self.ctx.run_ui(input, |ui| clicked = update_line(ui, line));
            out.textures_delta.clear();
            let texts = out
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    Shape::Text(t) => {
                        let shown = t.galley.rows.iter().map(|row| row.text()).collect();
                        Some((shown, t.galley.rect.translate(t.pos.to_vec2())))
                    }
                    _ => None,
                })
                .collect();
            (texts, clicked)
        }

        /// Clicks the text `label`, and gives what the line said to do.
        fn click(&self, line: &Line, label: &str) -> Option<Action> {
            self.frame(line, vec![]);
            let (texts, _) = self.frame(line, vec![]);
            let (_, rect) = texts
                .iter()
                .find(|(text, _)| text == label)
                .unwrap_or_else(|| panic!("no {label:?} in {texts:?}"));
            let pos = rect.center();
            self.frame(line, vec![Event::PointerMoved(pos)]);
            let button = |pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            self.frame(line, vec![button(true)]);
            self.frame(line, vec![button(false)]).1
        }
    }

    #[test]
    fn a_click_on_a_button_gives_its_action() {
        let app = App::new(600.0);
        let line = line(
            "My App 2.0.0 is available",
            vec![Action::Update, Action::WhatsNew],
        );
        assert_eq!(app.click(&line, "Update"), Some(Action::Update));
        assert_eq!(app.click(&line, "What's new"), Some(Action::WhatsNew));
        assert_eq!(app.click(&line, "My App 2.0.0 is available"), None);
    }

    #[test]
    fn a_long_text_is_cut_short_and_its_buttons_stay_in_the_window() {
        let app = App::new(420.0);
        let mut line = line(
            &format!(
                "Could not update to My App 2.0.0: {}",
                "no network ".repeat(20)
            ),
            vec![Action::TryAgain, Action::ReleasePage],
        );
        for progress in [None, Some(0.5)] {
            line.progress = progress;
            app.frame(&line, vec![]);
            let (texts, _) = app.frame(&line, vec![]);
            assert!(texts[0].0.ends_with('…'), "{texts:?}");
            for label in ["Try again", "Release page"] {
                let (_, rect) = texts.iter().find(|(text, _)| text == label).unwrap();
                assert!(rect.right() <= app.width, "{texts:?}");
            }
        }
    }

    #[test]
    fn a_text_with_room_is_shown_whole() {
        let app = App::new(600.0);
        let line = line("My App 1.0.0", vec![Action::Check]);
        let (texts, _) = app.frame(&line, vec![]);
        let shown: Vec<&str> = texts.iter().map(|(text, _)| text.as_str()).collect();
        assert_eq!(shown, ["My App 1.0.0", "Check for updates"]);
        assert!(texts[0].1.left() < pos2(20.0, 0.0).x);
    }
}
