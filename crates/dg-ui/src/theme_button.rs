//! The theme button and the list it opens: Match the system, then every
//! light and every dark theme by name. Moving through the list with the
//! keys shows each theme; Enter or a click keeps one, and Escape goes back
//! to the theme kept before. An app can add sections of its own after the
//! themes, such as grit's skins. When the list is taller than the window it
//! goes into columns side by side.
//!
//! ```ignore
//! dg_ui::theme::init(data_dir.join(dg_ui::theme::FILE), || None, cx);
//! // In the main view's `new`, with the window:
//! let themes = cx.new(|cx| ThemeButton::new(window, cx).in_status_bar());
//! // At the right of the status bar:
//! StatusBar::new(updater.clone()).theme(themes.clone())
//! ```
//!
//! The button shows the saved choice when it is made, shows it again when
//! the system turns light or dark, and saves what the user picks.

use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenuItem};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::theme::ThemeRegistry;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, Size, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::theme::{self, Appearance, Themes};

/// The menu item that opens a theme's folder in the system's file manager.
const REVEAL: &str = if cfg!(target_os = "macos") {
    "Show in Finder"
} else {
    "Show in Explorer"
};

type Contains = Rc<dyn Fn(&str, &App) -> bool>;
type Folder = Rc<dyn Fn(&str, &App) -> Option<PathBuf>>;

/// A section the app adds after the light and dark themes, for themes it
/// registered itself (grit's skins).
#[derive(Clone)]
pub struct Section {
    heading: SharedString,
    contains: Contains,
    folder: Option<Folder>,
}

impl Section {
    /// A section called `heading` for the themes `contains` says are in
    /// it. Those are left out of Light and Dark.
    pub fn new(
        heading: impl Into<SharedString>,
        contains: impl Fn(&str, &App) -> bool + 'static,
    ) -> Self {
        Self {
            heading: heading.into(),
            contains: Rc::new(contains),
            folder: None,
        }
    }

    /// Right-clicking a theme here offers to show the folder `folder` gives
    /// for it in the system's file manager.
    pub fn folder(mut self, folder: impl Fn(&str, &App) -> Option<PathBuf> + 'static) -> Self {
        self.folder = Some(Rc::new(folder));
        self
    }
}

/// What a [`ThemeButton`] tells its app.
pub enum ThemeEvent {
    /// The user picked a theme, and it shows, but it could not be saved.
    SaveFailed(SharedString),
}

/// The palette button that opens the theme list. Make it once per window,
/// with `cx.new`.
pub struct ThemeButton {
    picker: Entity<ThemePicker>,
    open: bool,
    tooltip: SharedString,
    size: Size,
    /// The list's corner that meets the button.
    anchor: Anchor,
    sections: Vec<Section>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<ThemeEvent> for ThemeButton {}

impl ThemeButton {
    /// Shows the saved choice in `window`, and again whenever the system
    /// turns light or dark while the choice is to match it.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        theme::saved(cx).apply(window, cx);
        let picker = cx.new(ThemePicker::new);
        let subscriptions = vec![
            cx.subscribe_in(&picker, window, Self::on_picker),
            cx.observe_window_appearance(window, |this, window, cx| {
                if !this.open && theme::saved(cx).appearance == Appearance::System {
                    theme::saved(cx).apply(window, cx);
                }
            }),
        ];
        Self {
            picker,
            open: false,
            tooltip: "Theme".into(),
            size: Size::default(),
            anchor: Anchor::TopRight,
            sections: Vec::new(),
            _subscriptions: subscriptions,
        }
    }

    /// The button's tooltip, "Theme" unless set.
    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = tooltip.into();
        self
    }

    /// The button's size, as other buttons beside it.
    pub fn size(mut self, size: impl Into<Size>) -> Self {
        self.size = size.into();
        self
    }

    /// Sized for [`crate::status_bar::StatusBar`], with the list opening
    /// upwards from the bottom of the window.
    pub fn in_status_bar(mut self) -> Self {
        self.size = Size::XSmall;
        self.anchor = Anchor::BottomRight;
        self
    }

    /// Whether the list is open: it takes the arrow keys while it is.
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Adds a section after the light and dark themes.
    pub fn section(mut self, section: Section) -> Self {
        self.sections.push(section);
        self
    }

    /// Opens the list with the keys on it, or closes it without picking:
    /// for a keyboard shortcut.
    pub fn toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.open {
            self.close(window, cx);
        } else {
            self.open(cx);
            let focus = self.picker.focus_handle(cx);
            window.focus(&focus, cx);
        }
    }

    fn open(&mut self, cx: &mut Context<Self>) {
        self.open = true;
        let sections = self.sections.clone();
        self.picker
            .update(cx, |picker, cx| picker.reset(&sections, cx));
        cx.notify();
    }

    /// Closes the list: back to the saved choice.
    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open = false;
        theme::saved(cx).apply(window, cx);
        cx.notify();
    }

    fn on_picker(
        &mut self,
        _: &Entity<ThemePicker>,
        event: &PickerEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            PickerEvent::Preview(themes) => themes.apply(window, cx),
            PickerEvent::Picked(themes) => {
                self.open = false;
                themes.apply(window, cx);
                if let Err(err) = theme::save(themes.clone(), cx) {
                    cx.emit(ThemeEvent::SaveFailed(
                        format!("Cannot save the theme: {err}").into(),
                    ));
                }
                cx.notify();
            }
            PickerEvent::Dismissed => self.close(window, cx),
        }
    }
}

impl Render for ThemeButton {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let picker = self.picker.clone();
        let this = cx.entity().downgrade();
        Popover::new("dg-theme-popover")
            .anchor(self.anchor)
            .open(self.open)
            .on_open_change(move |open, window, cx| {
                let _ = this.update(cx, |this, cx| {
                    if *open {
                        this.open(cx);
                    } else {
                        this.close(window, cx);
                    }
                });
            })
            .track_focus(&picker.focus_handle(cx))
            .trigger(
                Button::new("dg-theme")
                    .icon(Icon::empty().path("icons/palette.svg"))
                    .ghost()
                    .with_size(self.size)
                    .tooltip(self.tooltip.clone()),
            )
            .content(move |_, _, _| picker.clone())
    }
}

enum PickerEvent {
    /// Show this choice for now.
    Preview(Themes),
    /// Keep this choice.
    Picked(Themes),
    /// Close the list and go back to the saved choice.
    Dismissed,
}

enum Row {
    Heading(SharedString),
    Choice {
        label: SharedString,
        /// What picking it gives.
        themes: Themes,
        /// Its section's folder, for a right-click.
        folder: Option<Folder>,
        /// The choice on screen, ticked.
        checked: bool,
    },
}

struct ThemePicker {
    focus: FocusHandle,
    rows: Vec<Row>,
    /// The row the keys are on: always a choice, never a heading.
    cursor: usize,
    /// The rows in each column, set when drawn.
    columns: Vec<Range<usize>>,
    /// One per column, to find where its rows are on screen.
    column_scrolls: Vec<ScrollHandle>,
    /// The list scrolls when even its columns do not fit in the window.
    scroll: ScrollHandle,
    /// Scroll the cursor into view once the list is drawn.
    reveal_after_draw: bool,
}

impl EventEmitter<PickerEvent> for ThemePicker {}

impl Focusable for ThemePicker {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// `v` pixels at GPUI Kit's normal text size, in rems, so it grows with
/// an app's UI scale.
fn r(v: f32) -> Rems {
    rems(v / 16.)
}

impl ThemePicker {
    fn new(cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            rows: Vec::new(),
            cursor: 0,
            columns: Vec::new(),
            column_scrolls: Vec::new(),
            scroll: ScrollHandle::new(),
            reveal_after_draw: false,
        }
    }

    /// Lists the themes again, with the keys on the choice on screen.
    fn reset(&mut self, sections: &[Section], cx: &mut Context<Self>) {
        let saved = theme::saved(cx);
        let current = cx.theme().theme_name().clone();
        let themes: Vec<(SharedString, bool)> = ThemeRegistry::global(cx)
            .sorted_themes()
            .iter()
            .map(|theme| (theme.name.clone(), theme.mode.is_dark()))
            .collect();
        let system = saved.appearance == Appearance::System;
        let mut rows = vec![Row::Choice {
            label: Appearance::System.label().into(),
            themes: Themes {
                appearance: Appearance::System,
                ..saved.clone()
            },
            folder: None,
            checked: system,
        }];
        let mut cursor = 0;
        let in_app_section = |name: &str, cx: &App| sections.iter().any(|s| (s.contains)(name, cx));
        let mut add = |rows: &mut Vec<Row>,
                       heading: SharedString,
                       names: Vec<&(SharedString, bool)>,
                       folder: Option<Folder>| {
            if names.is_empty() {
                return;
            }
            rows.push(Row::Heading(heading));
            for (name, dark) in names {
                let on_screen = *name == current;
                if on_screen && !system {
                    cursor = rows.len();
                }
                rows.push(Row::Choice {
                    label: name.clone(),
                    themes: saved.picking(name, *dark),
                    folder: folder.clone(),
                    checked: on_screen,
                });
            }
        };
        for (heading, dark) in [("Light", false), ("Dark", true)] {
            let names = themes
                .iter()
                .filter(|(name, is_dark)| *is_dark == dark && !in_app_section(name, cx))
                .collect();
            add(&mut rows, heading.into(), names, None);
        }
        for section in sections {
            let names = themes
                .iter()
                .filter(|(name, _)| (section.contains)(name, cx))
                .collect();
            add(
                &mut rows,
                section.heading.clone(),
                names,
                section.folder.clone(),
            );
        }
        self.rows = rows;
        self.cursor = cursor;
        self.scroll.set_offset(Point::default());
        // Where the rows are is known only once they are drawn.
        self.reveal_after_draw = true;
        cx.notify();
    }

    fn themes_at(&self, ix: usize) -> Option<&Themes> {
        match self.rows.get(ix)? {
            Row::Choice { themes, .. } => Some(themes),
            Row::Heading(_) => None,
        }
    }

    /// The rows the keys stop at.
    fn stops(&self) -> Vec<usize> {
        (0..self.rows.len())
            .filter(|ix| self.themes_at(*ix).is_some())
            .collect()
    }

    /// Moves the keys to row `ix` and shows its choice, without saving it.
    fn preview(&mut self, ix: usize, cx: &mut Context<Self>) {
        let Some(themes) = self.themes_at(ix).cloned() else {
            return;
        };
        self.cursor = ix;
        self.reveal();
        cx.emit(PickerEvent::Preview(themes));
        cx.notify();
    }

    /// Scrolls the list so the row the keys are on is in view. It goes by
    /// where the rows were last drawn.
    fn reveal(&self) {
        let Some(col) = self.columns.iter().position(|c| c.contains(&self.cursor)) else {
            return;
        };
        let Some(row) = self
            .column_scrolls
            .get(col)
            .and_then(|handle| handle.bounds_for_item(self.cursor - self.columns[col].start))
        else {
            return;
        };
        let view = self.scroll.bounds();
        let mut offset = self.scroll.offset();
        if row.top() < view.top() {
            offset.y += view.top() - row.top();
        } else if row.bottom() > view.bottom() {
            offset.y -= row.bottom() - view.bottom();
        }
        self.scroll.set_offset(offset);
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

    fn on_key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        match key {
            "enter" => {
                if let Some(themes) = self.themes_at(self.cursor).cloned() {
                    cx.emit(PickerEvent::Picked(themes));
                }
            }
            "escape" => cx.emit(PickerEvent::Dismissed),
            "left" | "right" => {
                if let Some(ix) = self.beside(key == "right") {
                    self.preview(ix, cx);
                }
            }
            _ => {
                let stops = self.stops();
                let at = stops.iter().position(|ix| *ix == self.cursor);
                let Some(next) = step(key, at, stops.len(), stops.len()) else {
                    return;
                };
                if Some(next) != at {
                    self.preview(stops[next], cx);
                }
            }
        }
        cx.stop_propagation();
    }

    fn render_row(&self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        match &self.rows[ix] {
            Row::Heading(text) => div()
                .px_2()
                .pt_2()
                .pb_1()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(text.clone())
                .into_any_element(),
            Row::Choice {
                label,
                themes,
                folder,
                checked,
            } => {
                let themes = themes.clone();
                let folder = folder.as_ref().and_then(|folder| folder(label, cx));
                let row = h_flex()
                    .id(ix)
                    .gap_2()
                    .px_2()
                    .py_1()
                    .rounded(theme.radius)
                    .text_sm()
                    .when(ix == self.cursor, |el| el.bg(theme.accent))
                    .when(ix != self.cursor, |el| el.hover(|s| s.bg(theme.accent)))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(PickerEvent::Picked(themes.clone()));
                    }))
                    .child(div().flex_none().w(r(14.)).when(*checked, |el| {
                        el.child(Icon::empty().path("icons/check.svg").xsmall())
                    }))
                    .child(label.clone());
                match folder {
                    Some(folder) => row
                        .context_menu(move |menu, _, _| {
                            let folder = folder.clone();
                            menu.item(PopupMenuItem::new(REVEAL).on_click(move |_, _, cx| {
                                cx.open_with_system(&folder);
                            }))
                        })
                        .into_any_element(),
                    None => row.into_any_element(),
                }
            }
        }
    }
}

/// Where a key moves the cursor in a list of `len` rows: Up and Down by
/// one row, Page Up and Page Down by `page` rows, Home and End to the ends.
/// It never wraps around. `None` for any other key, or an empty list.
fn step(key: &str, current: Option<usize>, len: usize, page: usize) -> Option<usize> {
    let last = len.checked_sub(1)?;
    let at = current.unwrap_or(0).min(last);
    let next = match key {
        "up" => at.saturating_sub(1),
        "down" if current.is_none() => 0,
        "down" => at + 1,
        "pageup" => at.saturating_sub(page),
        "pagedown" => at + page,
        "home" => 0,
        "end" => last,
        _ => return None,
    };
    Some(next.min(last))
}

/// Splits rows into columns of at most `per` rows. `headings` says which
/// rows are headings. A column never ends on a heading, and a section that
/// does not fit in what is left of a column starts the next one.
fn split(headings: &[bool], per: usize) -> Vec<Range<usize>> {
    let per = per.max(2);
    let len = headings.len();
    let mut columns = Vec::new();
    let mut start = 0;
    while start < len {
        let mut end = (start + per).min(len);
        if end < len && !headings[end] {
            // The last section to begin in this column is cut off: start it
            // in the next column instead, unless it is the column's first.
            if let Some(h) = (start + 1..end).rev().find(|ix| headings[*ix]) {
                end = h;
            }
        }
        if end < len && end - start > 1 && headings[end - 1] {
            end -= 1;
        }
        columns.push(start..end);
        start = end;
    }
    columns
}

/// Splits rows into columns of at most `per` rows, but no more than
/// `max_columns` of them: past that the columns grow taller instead.
fn fit(headings: &[bool], per: usize, max_columns: usize) -> Vec<Range<usize>> {
    let mut per = per.max(2);
    loop {
        let columns = split(headings, per);
        if columns.len() <= max_columns.max(1) || per >= headings.len() {
            return columns;
        }
        per += 1;
    }
}

impl Render for ThemePicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Keep the list inside the window, below the button it hangs from.
        let rem = window.rem_size();
        let unit = |v: f32| rem * (v / 16.);
        let viewport = window.viewport_size();
        let room = (viewport.height - unit(90.)).max(unit(160.));
        // Rows are about two rems tall; columns about 190 pixels wide.
        let per = (room / (rem * 1.95)).floor().max(2.) as usize;
        let max_columns = ((viewport.width - unit(40.)) / unit(190.)).floor().max(1.) as usize;
        let headings: Vec<bool> = self
            .rows
            .iter()
            .map(|row| matches!(row, Row::Heading(_)))
            .collect();
        self.columns = fit(&headings, per, max_columns);
        while self.column_scrolls.len() < self.columns.len() {
            self.column_scrolls.push(ScrollHandle::new());
        }
        if std::mem::take(&mut self.reveal_after_draw) {
            cx.on_next_frame(window, |this, _, cx| {
                this.reveal();
                cx.notify();
            });
        }
        let columns: Vec<AnyElement> = self
            .columns
            .iter()
            .zip(&self.column_scrolls)
            .enumerate()
            .map(|(i, (rows, handle))| {
                v_flex()
                    .id(("dg-theme-column", i))
                    .track_scroll(handle)
                    .min_w(r(180.))
                    .children(rows.clone().map(|ix| self.render_row(ix, cx)))
                    .into_any_element()
            })
            .collect();
        div()
            .id("dg-theme-rows")
            .track_focus(&self.focus)
            .track_scroll(&self.scroll)
            .overflow_y_scroll()
            .on_key_down(cx.listener(Self::on_key_down))
            .max_h(room)
            .child(h_flex().items_start().gap_2().children(columns))
    }
}

#[cfg(test)]
mod tests {
    use super::{fit, split, step};

    /// Match the system, then Light with 8 themes, Dark with 18, and an
    /// app's section with 2.
    fn rows() -> Vec<bool> {
        let mut rows = vec![false];
        for count in [8, 18, 2] {
            rows.push(true);
            rows.extend(std::iter::repeat_n(false, count));
        }
        rows
    }

    #[test]
    fn rows_that_fit_stay_in_one_column() {
        assert_eq!(split(&rows(), 40), vec![0..32]);
    }

    #[test]
    fn a_section_that_does_not_fit_starts_the_next_column() {
        // Dark does not fit under Light, and the last section not under Dark.
        assert_eq!(split(&rows(), 20), vec![0..10, 10..29, 29..32]);
    }

    #[test]
    fn a_long_section_is_split_without_a_heading_at_a_column_end() {
        let rows = rows();
        for per in 2..rows.len() {
            let columns = split(&rows, per);
            assert_eq!(columns.first().map(|c| c.start), Some(0));
            assert_eq!(columns.last().map(|c| c.end), Some(rows.len()));
            for column in columns {
                assert!(column.len() <= per);
                assert!(column.len() == 1 || !rows[column.end - 1]);
            }
        }
    }

    #[test]
    fn columns_grow_taller_when_too_few_fit_across() {
        let columns = fit(&rows(), 4, 3);
        assert!(columns.len() <= 3);
        assert_eq!(columns.first().map(|c| c.start), Some(0));
        assert_eq!(columns.last().map(|c| c.end), Some(32));
    }

    #[test]
    fn keys_move_without_wrapping() {
        assert_eq!(step("down", Some(2), 3, 10), Some(2));
        assert_eq!(step("up", Some(0), 3, 10), Some(0));
        assert_eq!(step("down", None, 3, 10), Some(0));
        assert_eq!(step("end", Some(0), 3, 10), Some(2));
        assert_eq!(step("x", Some(0), 3, 10), None);
        assert_eq!(step("down", None, 0, 10), None);
    }
}
