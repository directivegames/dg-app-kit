//! The colour themes for the egui apps: the same themes and the same saved
//! choice as `dg_ui::theme` gives the GPUI apps. GitHub Light and GitHub
//! Dark are the light and dark themes unless the user picks others.
//!
//! Make an [`egui_theme_button::ThemeButton`](crate::egui_theme_button::ThemeButton)
//! once at start: it reads the user's choice from the app's `theme.json`,
//! shows it, and keeps what the user picks. egui's own widgets then have the
//! theme's colours. For what the app draws itself, ask [`current`] for the
//! theme on screen, every frame.
//!
//! Only colours change. Spacing, text sizes and corners stay as the app set
//! them, for example with `Context::all_styles_mut`.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use egui::{Color32, Context, Id, Stroke, ThemePreference, Visuals};
use serde::Deserialize;

pub use crate::choice::{Appearance, DEFAULT_DARK, FILE, THEMES, Themes};

/// The light theme unless the user picks another.
pub const DEFAULT_LIGHT: &str = "GitHub Light";

/// A colour theme.
#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    /// Its name, as in the list.
    pub name: String,
    /// A dark theme, with light text.
    pub dark: bool,
    /// Its colours.
    pub colors: Colors,
}

/// A theme's colours, by what they are for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Colors {
    /// Behind the app's main content.
    pub background: Color32,
    /// Behind side panels and lists.
    pub panel: Color32,
    /// Behind the title bar and the toolbar.
    pub title_bar: Color32,
    /// Behind the status bar.
    pub status_bar: Color32,
    /// Behind menus, lists that open and dialogs.
    pub popup: Color32,
    /// Lines between panels, and around fields and buttons.
    pub border: Color32,
    /// Text.
    pub text: Color32,
    /// Text that matters less: hints, units, headings in a list.
    pub muted: Color32,
    /// Behind a button.
    pub button: Color32,
    /// Behind a button under the mouse.
    pub button_hover: Color32,
    /// Behind a button held down.
    pub button_active: Color32,
    /// Behind the main button, the one Enter presses.
    pub primary: Color32,
    /// Text on [`Colors::primary`].
    pub on_primary: Color32,
    /// Behind what is selected, under normal text.
    pub selection: Color32,
    /// Around what has the keyboard.
    pub focus: Color32,
    /// Links, and other text or marks that should stand out.
    pub link: Color32,
    /// Something is wrong.
    pub error: Color32,
    /// Something may be wrong.
    pub warning: Color32,
    /// Something is right.
    pub success: Color32,
    /// Something to know.
    pub info: Color32,
    /// The theme's red, readable as text on its backgrounds, as are the
    /// five after it.
    pub red: Color32,
    /// The theme's green.
    pub green: Color32,
    /// The theme's blue.
    pub blue: Color32,
    /// The theme's yellow.
    pub yellow: Color32,
    /// The theme's magenta.
    pub magenta: Color32,
    /// The theme's cyan.
    pub cyan: Color32,
}

/// `top`, at `amount` of its own strength (0 to 1), over `base`.
pub fn mix(base: Color32, top: Color32, amount: f32) -> Color32 {
    let amount = amount.clamp(0.0, 1.0) * f32::from(top.a()) / 255.0;
    let [r, g, b, _] = top.to_srgba_unmultiplied();
    let at = |base: u8, top: u8| {
        let (base, top) = (f32::from(base), f32::from(top));
        (base + (top - base) * amount).round() as u8
    };
    Color32::from_rgb(at(base.r(), r), at(base.g(), g), at(base.b(), b))
}

#[derive(Deserialize)]
struct File {
    themes: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    name: String,
    mode: String,
    colors: BTreeMap<String, String>,
}

impl Entry {
    fn theme(self) -> Theme {
        // A test checks that every theme has every colour asked for here.
        let get = |key: &str| {
            self.colors
                .get(key)
                .and_then(|hex| Color32::from_hex(hex).ok())
                .unwrap_or(Color32::GRAY)
        };
        let background = get("background");
        let text = get("foreground");
        let button = get("secondary.background");
        Theme {
            dark: self.mode == "dark",
            colors: Colors {
                background,
                panel: get("sidebar.background"),
                title_bar: get("title_bar.background"),
                status_bar: get("status_bar.background"),
                popup: get("popover.background"),
                border: get("border"),
                text,
                // As it is, some themes' is too faint to read at small sizes.
                muted: mix(get("muted.foreground"), text, 0.25),
                button,
                // Some themes give a button the same colour in every state.
                button_hover: mix(button, text, 0.08),
                button_active: mix(button, text, 0.16),
                primary: get("primary.background"),
                on_primary: get("primary.foreground"),
                selection: mix(background, get("selection.background"), 1.0),
                focus: get("ring"),
                link: get("link"),
                error: get("danger.background"),
                warning: get("warning.background"),
                success: get("success.background"),
                info: get("info.background"),
                red: get("base.red"),
                green: get("base.green"),
                blue: get("base.blue"),
                yellow: get("base.yellow"),
                magenta: get("base.magenta"),
                cyan: get("base.cyan"),
            },
            name: self.name,
        }
    }
}

static ALL: LazyLock<Vec<Theme>> = LazyLock::new(|| {
    let file: File = serde_json::from_str(THEMES).expect("themes.json is built in and tested");
    let mut themes: Vec<Theme> = file.themes.into_iter().map(Entry::theme).collect();
    themes.sort_by_key(|theme| (theme.dark, theme.name.to_lowercase()));
    themes
});

/// Every theme: the light ones, then the dark ones, each by name.
pub fn all() -> &'static [Theme] {
    &ALL
}

/// The theme called `name`.
pub fn find(name: &str) -> Option<&'static Theme> {
    ALL.iter().find(|theme| theme.name == name)
}

/// The light or dark theme called `name`, or the usual one when there is
/// none: a GPUI app may have saved a theme of its own.
fn resolve(name: Option<&str>, dark: bool) -> &'static Theme {
    let usual = if dark { DEFAULT_DARK } else { DEFAULT_LIGHT };
    name.and_then(find)
        .filter(|theme| theme.dark == dark)
        .or_else(|| find(usual))
        .expect("the usual themes are built in")
}

/// The light and the dark theme in use.
#[derive(Clone, Copy)]
struct InUse {
    light: &'static Theme,
    dark: &'static Theme,
}

fn in_use_id() -> Id {
    Id::unique("dg-ui themes in use")
}

/// The theme on screen: the user's light or dark theme, as the choice and
/// the system say.
pub fn current(ctx: &Context) -> &'static Theme {
    let in_use = ctx.data(|data| data.get_temp::<InUse>(in_use_id()));
    let dark = ctx.theme() == egui::Theme::Dark;
    match in_use {
        Some(themes) if dark => themes.dark,
        Some(themes) => themes.light,
        None => resolve(None, dark),
    }
}

/// Shows `themes`, from the next frame on. With [`Appearance::System`] egui
/// follows the system by itself.
///
/// egui asks the window to match, with `ViewportCommand::SetTheme`. An app
/// that runs egui without eframe has to pass that on to its window.
pub fn apply(themes: &Themes, ctx: &Context) {
    let light = resolve(themes.light.as_deref(), false);
    let dark = resolve(themes.dark.as_deref(), true);
    ctx.data_mut(|data| data.insert_temp(in_use_id(), InUse { light, dark }));
    ctx.style_mut_of(egui::Theme::Light, |style| light.paint(&mut style.visuals));
    ctx.style_mut_of(egui::Theme::Dark, |style| dark.paint(&mut style.visuals));
    ctx.set_theme(match themes.appearance {
        Appearance::System => ThemePreference::System,
        Appearance::Light => ThemePreference::Light,
        Appearance::Dark => ThemePreference::Dark,
    });
    ctx.request_repaint();
}

impl Theme {
    /// Puts the theme's colours in `visuals`, and changes nothing else in it.
    pub fn paint(&self, visuals: &mut Visuals) {
        let c = &self.colors;
        let v = visuals;
        v.dark_mode = self.dark;
        v.override_text_color = None;
        v.weak_text_color = Some(c.muted);
        v.hyperlink_color = c.link;
        v.warn_fg_color = c.warning;
        v.error_fg_color = c.error;
        v.panel_fill = c.panel;
        v.window_fill = c.popup;
        v.window_stroke = Stroke::new(1.0, c.border);
        v.extreme_bg_color = c.background;
        v.text_edit_bg_color = Some(c.background);
        v.faint_bg_color = mix(c.panel, c.text, 0.04);
        v.code_bg_color = c.button;
        v.text_cursor.stroke.color = c.text;
        v.selection.bg_fill = c.selection;
        v.selection.stroke.color = c.text;

        let w = &mut v.widgets;
        w.noninteractive.bg_fill = c.panel;
        w.noninteractive.weak_bg_fill = c.panel;
        w.noninteractive.bg_stroke = Stroke::new(1.0, c.border);
        w.noninteractive.fg_stroke.color = c.text;
        // `weak_bg_fill` is behind buttons; `bg_fill` is behind checkboxes,
        // slider rails and scroll handles, which must show up on a panel.
        let mark = |amount| mix(c.panel, c.text, amount);
        for (state, button, mark, border) in [
            (&mut w.inactive, c.button, mark(0.14), c.border),
            (&mut w.hovered, c.button_hover, mark(0.22), c.muted),
            (&mut w.active, c.button_active, mark(0.30), c.focus),
            (&mut w.open, c.button_hover, mark(0.22), c.border),
        ] {
            state.weak_bg_fill = button;
            state.bg_fill = mark;
            state.bg_stroke = Stroke::new(1.0, border);
            state.fg_stroke.color = c.text;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_theme_has_every_colour_the_egui_apps_use() {
        let file: File = serde_json::from_str(THEMES).unwrap();
        assert_eq!(file.themes.len(), all().len());
        for entry in &file.themes {
            for key in [
                "background",
                "foreground",
                "sidebar.background",
                "title_bar.background",
                "status_bar.background",
                "popover.background",
                "border",
                "muted.foreground",
                "secondary.background",
                "primary.background",
                "primary.foreground",
                "selection.background",
                "ring",
                "link",
                "danger.background",
                "warning.background",
                "success.background",
                "info.background",
                "base.red",
                "base.green",
                "base.blue",
                "base.yellow",
                "base.magenta",
                "base.cyan",
            ] {
                let hex = entry.colors.get(key);
                assert!(
                    hex.is_some_and(|hex| Color32::from_hex(hex).is_ok()),
                    "{} has no usable {key}: {hex:?}",
                    entry.name
                );
            }
        }
    }

    #[test]
    fn text_is_readable_on_everything_behind_it() {
        fn light(c: Color32) -> f32 {
            let [r, g, b, _] = egui::Rgba::from(c).to_array();
            0.2126 * r + 0.7152 * g + 0.0722 * b
        }
        for theme in all() {
            let c = &theme.colors;
            for (what, behind) in [
                ("background", c.background),
                ("panel", c.panel),
                ("popup", c.popup),
                ("button", c.button_active),
                ("selection", c.selection),
            ] {
                let (a, b) = (light(c.text), light(behind));
                let contrast = (a.max(b) + 0.05) / (a.min(b) + 0.05);
                // Solarized is this soft by design.
                assert!(contrast > 2.8, "{} on {what}: {contrast:.1}", theme.name);
                assert_eq!(a > b, theme.dark, "{} on {what}", theme.name);
            }
        }
    }

    #[test]
    fn a_theme_changes_the_colours_and_leaves_the_corners() {
        let ctx = Context::default();
        ctx.all_styles_mut(|style| {
            style.visuals.window_corner_radius = egui::CornerRadius::same(3);
        });
        apply(&Themes::default().picking("Nord", true), &ctx);
        assert_eq!(current(&ctx).name, "Nord");
        let visuals = ctx.style_of(egui::Theme::Dark).visuals.clone();
        assert_eq!(visuals.panel_fill, Color32::from_rgb(0x2e, 0x34, 0x40));
        assert_eq!(visuals.window_corner_radius, egui::CornerRadius::same(3));
    }

    #[test]
    fn the_system_decides_between_the_light_and_the_dark_theme() {
        let ctx = Context::default();
        let mut themes = Themes::default().picking("Nord", true);
        themes.appearance = Appearance::System;
        apply(&themes, &ctx);
        for (system, name) in [
            (egui::Theme::Light, DEFAULT_LIGHT),
            (egui::Theme::Dark, "Nord"),
        ] {
            let input = egui::RawInput {
                system_theme: Some(system),
                ..Default::default()
            };
            let mut seen = "";
            let mut out = ctx.run_ui(input, |ui| seen = &current(ui.ctx()).name);
            out.textures_delta.clear();
            assert_eq!(seen, name);
        }
    }

    #[test]
    fn a_theme_egui_does_not_have_falls_back_to_the_usual_one() {
        assert_eq!(resolve(Some("Default Light"), false).name, DEFAULT_LIGHT);
        // A light theme cannot stand in for the dark one.
        assert_eq!(resolve(Some("One Light"), true).name, DEFAULT_DARK);
    }
}
