//! The theme button and the list it opens, for the egui apps: the same as
//! `dg_ui::theme_button` in the GPUI apps. Match the system, then every light and every
//! dark theme by name. Moving through the list with the keys shows each
//! theme; Enter or a click keeps one, and Escape goes back to the theme kept
//! before. When the list is taller than the window it goes into columns side
//! by side.
//!
//! ```no_run
//! # let ctx = egui::Context::default();
//! # let data_dir = std::path::PathBuf::new();
//! use dg_ui::{egui_theme, egui_theme_button::{ThemeButton, ThemeEvent}};
//!
//! // Once, at start:
//! let file = data_dir.join(egui_theme::FILE);
//! let mut themes = ThemeButton::new(file, || None, &ctx).in_status_bar();
//! // Every frame, at the right of the status bar:
//! # ctx.run_ui(Default::default(), |ui| {
//! if let Some(ThemeEvent::SaveFailed(text)) = themes.show(ui) {
//!     eprintln!("{text}");
//! }
//! # }).textures_delta.clear();
//! ```
//!
//! The list takes the arrow keys, Enter and Escape while it is open, so the
//! app must leave them alone while [`ThemeButton::is_open`].

use std::io;
use std::path::PathBuf;

use egui::{
    Align2, Color32, Context, Id, Key, Modifiers, Painter, Popup, PopupCloseBehavior, Pos2, Rect,
    RectAlign, Response, Role, ScrollArea, Sense, Stroke, TextStyle, Ui, WidgetInfo, pos2, vec2,
};

use crate::choice::{Appearance, Themes};
use crate::egui_theme::{all, apply, current};
use crate::list::{fit, step};

/// What a [`ThemeButton`] tells its app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThemeEvent {
    /// The user picked a theme, and it shows, but it could not be saved.
    SaveFailed(String),
}

type Save = Box<dyn FnMut(&Themes) -> io::Result<()>>;

/// The palette button that opens the theme list. Make it once per app, and
/// call [`ThemeButton::show`] every frame.
pub struct ThemeButton {
    saved: Themes,
    save: Save,
    tooltip: String,
    /// The list opens upwards.
    up: bool,
    open: bool,
    rows: Vec<Row>,
    /// The row the keys are on: always a choice, never a heading.
    cursor: usize,
    /// The rows in each column, set when drawn.
    columns: Vec<std::ops::Range<usize>>,
    /// Scroll the cursor into view in this many more frames: the list has
    /// its size only from the second one on.
    reveal: u8,
}

enum Row {
    Heading(&'static str),
    Choice {
        label: &'static str,
        /// What picking it gives.
        themes: Themes,
        /// The choice on screen, ticked.
        checked: bool,
    },
}

/// The keys the open list answers to, and [`step`]'s names for those that
/// move up and down.
const KEYS: [(Key, &str); 10] = [
    (Key::Escape, ""),
    (Key::Enter, ""),
    (Key::ArrowLeft, ""),
    (Key::ArrowRight, ""),
    (Key::ArrowUp, "up"),
    (Key::ArrowDown, "down"),
    (Key::PageUp, "pageup"),
    (Key::PageDown, "pagedown"),
    (Key::Home, "home"),
    (Key::End, "end"),
];

impl ThemeButton {
    /// Reads the user's choice from `file` (`theme.json` in the app's data
    /// folder), shows it, and saves there what the user picks.
    ///
    /// When `file` does not exist yet, `legacy` gives the choice the app
    /// saved elsewhere before it used dg-ui for this, if any, and it is
    /// written to `file` at once.
    pub fn new(
        file: impl Into<PathBuf>,
        legacy: impl FnOnce() -> Option<Themes>,
        ctx: &Context,
    ) -> Self {
        let file = file.into();
        let themes = Themes::load_or(&file, legacy);
        Self::with_store(themes, move |themes| themes.save(&file), ctx)
    }

    /// Shows `themes`, and gives `save` what the user picks: for an app that
    /// keeps it somewhere other than in a file, such as in a browser.
    pub fn with_store(
        themes: Themes,
        save: impl FnMut(&Themes) -> io::Result<()> + 'static,
        ctx: &Context,
    ) -> Self {
        apply(&themes, ctx);
        Self {
            saved: themes,
            save: Box::new(save),
            tooltip: "Theme".into(),
            up: false,
            open: false,
            rows: Vec::new(),
            cursor: 0,
            columns: Vec::new(),
            reveal: 0,
        }
    }

    /// The button's tooltip, "Theme" unless set.
    pub fn tooltip(mut self, tooltip: impl Into<String>) -> Self {
        self.tooltip = tooltip.into();
        self
    }

    /// The list opens upwards, from the bottom of the window.
    pub fn in_status_bar(mut self) -> Self {
        self.up = true;
        self
    }

    /// Whether the list is open: it takes the arrow keys, Enter and Escape
    /// while it is.
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// The choice kept, which is not the one on screen while the user moves
    /// through the list.
    pub fn saved(&self) -> &Themes {
        &self.saved
    }

    /// Opens the list, or closes it without picking: for a menu item or a
    /// keyboard shortcut.
    pub fn toggle(&mut self, ctx: &Context) {
        if self.open {
            self.close(ctx);
        } else {
            self.open(ctx);
        }
    }

    fn open(&mut self, ctx: &Context) {
        self.open = true;
        self.reveal = 3;
        let on_screen = current(ctx);
        let system = self.saved.appearance == Appearance::System;
        self.cursor = 0;
        self.rows = vec![Row::Choice {
            label: Appearance::System.label(),
            themes: Themes {
                appearance: Appearance::System,
                ..self.saved.clone()
            },
            checked: system,
        }];
        for (heading, dark) in [("Light", false), ("Dark", true)] {
            self.rows.push(Row::Heading(heading));
            for theme in all().iter().filter(|theme| theme.dark == dark) {
                let checked = theme.name == on_screen.name;
                if checked && !system {
                    self.cursor = self.rows.len();
                }
                self.rows.push(Row::Choice {
                    label: &theme.name,
                    themes: self.saved.picking(&theme.name, dark),
                    checked,
                });
            }
        }
    }

    /// Closes the list: back to the saved choice.
    fn close(&mut self, ctx: &Context) {
        self.open = false;
        apply(&self.saved, ctx);
    }

    fn pick(&mut self, ix: usize, ctx: &Context) -> Option<ThemeEvent> {
        let themes = self.themes_at(ix)?.clone();
        self.open = false;
        apply(&themes, ctx);
        self.saved = themes;
        let err = (self.save)(&self.saved).err()?;
        Some(ThemeEvent::SaveFailed(format!(
            "Cannot save the theme: {err}"
        )))
    }

    fn themes_at(&self, ix: usize) -> Option<&Themes> {
        match self.rows.get(ix)? {
            Row::Choice { themes, .. } => Some(themes),
            Row::Heading(_) => None,
        }
    }

    /// Moves the keys to row `ix` and shows its choice, without saving it.
    fn preview(&mut self, ix: usize, ctx: &Context) {
        if let Some(themes) = self.themes_at(ix) {
            apply(themes, ctx);
            self.cursor = ix;
            self.reveal = 1;
        }
    }

    /// The choice in the column left or right of the cursor, on the row
    /// nearest to it.
    fn beside(&self, right: bool) -> Option<usize> {
        let col = self.columns.iter().position(|c| c.contains(&self.cursor))?;
        let other = if right { col + 1 } else { col.checked_sub(1)? };
        let target = self.columns.get(other)?;
        let want = target.start + (self.cursor - self.columns[col].start);
        target
            .clone()
            .filter(|ix| self.themes_at(*ix).is_some())
            .min_by_key(|ix| ix.abs_diff(want))
    }

    /// Takes the keys the open list answers to.
    fn keys(&mut self, ctx: &Context) -> Option<ThemeEvent> {
        // A text field would take them as well.
        ctx.memory_mut(|memory| {
            if let Some(id) = memory.focused() {
                memory.surrender_focus(id);
            }
        });
        // In the order they were pressed: a slow frame brings several.
        let mut pressed = Vec::new();
        ctx.input_mut(|input| {
            input.events.retain(|event| match event {
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                    ..
                } if KEYS.iter().any(|(own, _)| own == key) => {
                    pressed.push(*key);
                    false
                }
                _ => true,
            });
        });
        for key in pressed {
            match key {
                Key::Escape => {
                    self.close(ctx);
                    return None;
                }
                Key::Enter => return self.pick(self.cursor, ctx),
                Key::ArrowLeft | Key::ArrowRight => {
                    if let Some(ix) = self.beside(key == Key::ArrowRight) {
                        self.preview(ix, ctx);
                    }
                }
                _ => self.move_by(key, ctx),
            }
        }
        None
    }

    /// Moves the cursor as `key` says, one of those with a name in [`KEYS`].
    fn move_by(&mut self, key: Key, ctx: &Context) {
        let Some(name) = KEYS.iter().find(|(own, _)| *own == key).map(|(_, n)| *n) else {
            return;
        };
        // The rows the keys stop at.
        let stops: Vec<usize> = (0..self.rows.len())
            .filter(|ix| self.themes_at(*ix).is_some())
            .collect();
        let at = stops.iter().position(|ix| *ix == self.cursor);
        if let Some(next) = step(name, at, stops.len(), stops.len())
            && Some(next) != at
        {
            self.preview(stops[next], ctx);
        }
    }

    /// Draws the button in `ui`, and the list while it is open.
    pub fn show(&mut self, ui: &mut Ui) -> Option<ThemeEvent> {
        let ctx = ui.ctx().clone();
        let mut event = None;
        if self.open {
            event = self.keys(&ctx);
        }
        let button = palette_button(ui, self.open, &self.tooltip);
        if button.clicked() {
            self.toggle(&ctx);
        }
        if self.open {
            let picked = self.list(&button);
            if let Some(ix) = picked {
                event = self.pick(ix, &ctx);
            } else if !self.open {
                // A click elsewhere closed it.
                self.close(&ctx);
            }
        }
        event
    }

    /// Draws the open list. The row clicked, if one was.
    fn list(&mut self, button: &Response) -> Option<usize> {
        let window = button.ctx.content_rect();
        let style = button.ctx.global_style();
        let row = style.spacing.interact_size.y.max(20.0);
        let gap = 4.0;
        // The frame's margins and lines, and a little air at the window's edge.
        let edge = style.spacing.menu_margin.sum() + vec2(10.0, 10.0);
        let height = if self.up {
            button.rect.top() - window.top()
        } else {
            window.bottom() - button.rect.bottom()
        } - gap
            - edge.y;
        let font = TextStyle::Button.resolve(&style);
        let label = self
            .rows
            .iter()
            .map(|row| {
                let (Row::Heading(text) | Row::Choice { label: text, .. }) = row;
                let galley = button.ctx.fonts_mut(|fonts| {
                    fonts.layout_no_wrap((*text).to_owned(), font.clone(), Color32::WHITE)
                });
                galley.size().x
            })
            .fold(0.0, f32::max);
        let width = (label + TICK + 14.0).ceil();

        let headings: Vec<bool> = self
            .rows
            .iter()
            .map(|row| matches!(row, Row::Heading(_)))
            .collect();
        let per = (height / row).floor().max(2.0) as usize;
        let across = ((window.width() - edge.x) / width).floor().max(1.0) as usize;
        self.columns = fit(&headings, per, across);

        let reveal = self.reveal > 0;
        self.reveal = self.reveal.saturating_sub(1);
        let mut open = true;
        let mut picked = None;
        Popup::from_response(button)
            .id(Id::unique("dg-ui theme list"))
            .open_bool(&mut open)
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .align(if self.up {
                RectAlign::TOP_END
            } else {
                RectAlign::BOTTOM_END
            })
            .gap(gap)
            .show(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                // egui gives a popup 400 points unless told otherwise.
                let height = height.max(row * 2.0);
                ui.set_max_height(height);
                ScrollArea::vertical().max_height(height).show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        for column in &self.columns {
                            ui.vertical(|ui| {
                                ui.set_width(width);
                                for ix in column.clone() {
                                    let on = ix == self.cursor;
                                    let size = vec2(width, row);
                                    let response = draw_row(ui, &self.rows[ix], on, size);
                                    if on && reveal {
                                        response.scroll_to_me(None);
                                    }
                                    if response.clicked() {
                                        picked = Some(ix);
                                    }
                                }
                            });
                        }
                    });
                });
            });
        if reveal {
            button.ctx.request_repaint();
        }
        self.open = open;
        picked
    }
}

/// The room for the tick before a theme's name.
const TICK: f32 = 24.0;

fn draw_row(ui: &mut Ui, row: &Row, cursor: bool, size: egui::Vec2) -> Response {
    let visuals = ui.visuals().clone();
    match row {
        Row::Heading(text) => {
            let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
            ui.painter().text(
                rect.left_center() + vec2(8.0, 2.0),
                Align2::LEFT_CENTER,
                text,
                TextStyle::Small.resolve(ui.style()),
                visuals.weak_text_color(),
            );
            response
        }
        Row::Choice { label, checked, .. } => {
            let (rect, response) = ui.allocate_exact_size(size, Sense::CLICK);
            response
                .widget_info(|| WidgetInfo::selected(Role::ListBoxOption, true, *checked, *label));
            let fill = if cursor {
                Some(visuals.selection.bg_fill)
            } else if response.hovered() {
                Some(visuals.widgets.hovered.weak_bg_fill)
            } else {
                None
            };
            let painter = ui.painter();
            if let Some(fill) = fill {
                painter.rect_filled(rect, 4.0, fill);
            }
            let color = visuals.widgets.inactive.fg_stroke.color;
            if *checked {
                let c = rect.left_center() + vec2(TICK / 2.0, 0.0);
                painter.line(
                    vec![
                        c + vec2(-4.0, 0.0),
                        c + vec2(-1.0, 3.0),
                        c + vec2(4.5, -3.5),
                    ],
                    Stroke::new(1.5, color),
                );
            }
            painter.text(
                rect.left_center() + vec2(TICK, 0.0),
                Align2::LEFT_CENTER,
                label,
                TextStyle::Button.resolve(ui.style()),
                color,
            );
            response
        }
    }
}

fn palette_button(ui: &mut Ui, open: bool, tooltip: &str) -> Response {
    let side = ui.spacing().interact_size.y;
    let (rect, response) = ui.allocate_exact_size(vec2(side + 4.0, side), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, tooltip));
    let visuals = ui.visuals();
    if open || response.hovered() || response.has_focus() {
        ui.painter()
            .rect_filled(rect, 4.0, visuals.widgets.hovered.weak_bg_fill);
    }
    let icon = Rect::from_center_size(rect.center(), vec2(1.0, 1.0) * (side * 0.7).min(16.0));
    draw_palette(ui.painter(), icon, visuals.text_color());
    if open {
        response
    } else {
        response.on_hover_text(tooltip)
    }
}

/// Lucide's palette icon, as the GPUI apps have it: its outline and its four
/// dots, in a square of 24.
fn draw_palette(painter: &Painter, rect: Rect, color: Color32) {
    const OUTLINE: [(f32, f32); 30] = [
        (12.0, 22.0),
        (8.2, 21.2),
        (4.9, 19.1),
        (2.8, 15.8),
        (2.0, 12.0),
        (2.8, 8.2),
        (4.9, 4.9),
        (8.2, 2.8),
        (12.0, 2.0),
        (15.8, 2.7),
        (19.1, 4.6),
        (21.2, 7.6),
        (22.0, 11.0),
        (21.6, 12.9),
        (20.5, 14.5),
        (18.9, 15.6),
        (17.0, 16.0),
        (14.8, 16.0),
        (14.1, 16.1),
        (13.6, 16.5),
        (13.2, 17.0),
        (13.0, 17.6),
        (13.1, 18.2),
        (13.3, 18.8),
        (13.7, 19.2),
        (13.9, 19.8),
        (14.0, 20.4),
        (13.8, 21.0),
        (13.4, 21.5),
        (12.9, 21.9),
    ];
    const DOTS: [(f32, f32); 4] = [(13.5, 6.5), (17.5, 10.5), (6.5, 12.5), (8.5, 7.5)];
    let scale = rect.width() / 24.0;
    let at = |(x, y): (f32, f32)| -> Pos2 { rect.min + pos2(x, y).to_vec2() * scale };
    painter.add(egui::Shape::closed_line(
        OUTLINE.map(at).to_vec(),
        Stroke::new((1.8 * scale).max(1.0), color),
    ));
    for dot in DOTS {
        painter.circle_filled(at(dot), (1.4 * scale).max(0.9), color);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use egui::{Event, Frame, Panel, PointerButton, RawInput};

    use super::*;

    struct App {
        ctx: Context,
        button: ThemeButton,
        kept: Rc<RefCell<Vec<Themes>>>,
        size: egui::Vec2,
        /// Where the button was drawn.
        at: Pos2,
        event: Option<ThemeEvent>,
    }

    impl App {
        fn new(themes: Themes, size: egui::Vec2) -> Self {
            let ctx = Context::default();
            let kept = Rc::new(RefCell::new(Vec::new()));
            let store = kept.clone();
            let save = move |themes: &Themes| {
                store.borrow_mut().push(themes.clone());
                Ok(())
            };
            let button = ThemeButton::with_store(themes, save, &ctx).in_status_bar();
            let mut app = Self {
                ctx,
                button,
                kept,
                size,
                at: Pos2::ZERO,
                event: None,
            };
            app.frames(vec![]);
            app
        }

        /// A frame with `events`, then two without.
        fn frames(&mut self, events: Vec<Event>) {
            for events in [events, vec![], vec![]] {
                let input = RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
                    events,
                    ..Default::default()
                };
                let mut out = self.ctx.run_ui(input, |ui| {
                    Panel::bottom("bar").frame(Frame::NONE).show(ui, |ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            self.at = ui.max_rect().right_center() - vec2(8.0, 0.0);
                            let event = self.button.show(ui);
                            self.event = event.or(self.event.take());
                        });
                    });
                });
                out.textures_delta.clear();
            }
        }

        fn key(&mut self, key: Key) {
            self.keys(&[key]);
        }

        /// All of `keys` in one frame.
        fn keys(&mut self, keys: &[Key]) {
            let event = |key: &Key| Event::Key {
                key: *key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            };
            self.frames(keys.iter().map(event).collect());
        }

        fn click(&mut self, pos: Pos2) {
            self.frames(vec![Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                self.frames(vec![Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                }]);
            }
        }

        fn on_screen(&self) -> &'static str {
            &current(&self.ctx).name
        }
    }

    fn nord() -> Themes {
        Themes::default().picking("Nord", true)
    }

    const BIG: egui::Vec2 = vec2(1200.0, 900.0);

    #[test]
    fn the_keys_show_a_theme_and_enter_keeps_it() {
        let mut app = App::new(nord(), BIG);
        app.click(app.at);
        assert!(app.button.is_open());
        app.key(Key::ArrowDown);
        assert_eq!(app.on_screen(), "One Dark Pro");
        assert!(app.kept.borrow().is_empty(), "nothing is kept yet");
        app.key(Key::Enter);
        assert!(!app.button.is_open());
        assert_eq!(app.on_screen(), "One Dark Pro");
        assert_eq!(*app.kept.borrow(), [nord().picking("One Dark Pro", true)]);
    }

    #[test]
    fn keys_pressed_during_a_slow_frame_all_count_in_their_order() {
        let mut app = App::new(nord(), BIG);
        app.click(app.at);
        app.keys(&[Key::Home, Key::ArrowDown, Key::ArrowDown, Key::Enter]);
        assert!(!app.button.is_open());
        assert_eq!(app.on_screen(), "Catppuccin Latte");
        assert_eq!(app.kept.borrow().len(), 1);
    }

    #[test]
    fn escape_and_a_click_elsewhere_go_back_to_the_theme_kept_before() {
        let mut app = App::new(nord(), BIG);
        for by_click in [false, true] {
            app.click(app.at);
            app.key(Key::Home);
            app.key(Key::ArrowDown);
            assert_eq!(app.on_screen(), "Ayu Light");
            if by_click {
                app.click(pos2(5.0, 5.0));
            } else {
                app.key(Key::Escape);
            }
            assert!(!app.button.is_open());
            assert_eq!(app.on_screen(), "Nord");
        }
        assert!(app.kept.borrow().is_empty());
    }

    #[test]
    fn a_click_on_the_button_closes_the_open_list() {
        let mut app = App::new(nord(), BIG);
        app.click(app.at);
        assert!(app.button.is_open());
        app.click(app.at);
        assert!(!app.button.is_open());
    }

    #[test]
    fn a_click_on_a_theme_keeps_it() {
        let mut app = App::new(nord(), BIG);
        app.click(app.at);
        let list = Popup::is_id_open(&app.ctx, Id::unique("dg-ui theme list"));
        assert!(!list, "the button keeps the list open, not egui's memory");
        // The last row is at the bottom of the list, just above the button.
        app.click(app.at - vec2(60.0, 40.0));
        assert!(!app.button.is_open());
        assert_eq!(app.kept.borrow().len(), 1);
        assert_eq!(app.on_screen(), "Tokyo Night");
    }

    #[test]
    fn a_list_taller_than_the_window_goes_into_columns() {
        let mut app = App::new(nord(), vec2(900.0, 300.0));
        app.click(app.at);
        assert!(app.button.columns.len() > 1, "{:?}", app.button.columns);
        let column = |app: &App| {
            let columns = &app.button.columns;
            columns.iter().position(|c| c.contains(&app.button.cursor))
        };
        assert_eq!(column(&app), Some(1));
        app.key(Key::ArrowLeft);
        assert_eq!(column(&app), Some(0));
        app.key(Key::ArrowRight);
        assert_eq!(column(&app), Some(1));
    }

    #[test]
    fn a_theme_that_cannot_be_saved_still_shows() {
        let mut app = App::new(nord(), BIG);
        app.button.save = Box::new(|_| Err(io::Error::other("the disk is full")));
        app.click(app.at);
        app.key(Key::ArrowDown);
        app.key(Key::Enter);
        assert_eq!(app.on_screen(), "One Dark Pro");
        let text = "Cannot save the theme: the disk is full".to_string();
        assert_eq!(app.event, Some(ThemeEvent::SaveFailed(text)));
    }
}
