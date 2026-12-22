//! The colour themes the apps share: GitHub Dark and Light, One Dark Pro,
//! Dracula, Nord, Solarized and more, on top of GPUI Kit's own light and
//! dark themes. GitHub Dark is the dark theme unless the user picks another.
//!
//! Call [`init`] once at start: it adds the themes and reads the user's
//! choice from the app's `theme.json`. Then put a
//! [`ThemeButton`](crate::theme_button::ThemeButton) in the window, which
//! shows the choice, follows the system, and lets the user pick and keeps
//! what they pick.
//!
//! The colours are copied from each theme's published VS Code theme file by
//! `gen_themes.py`, beside this crate's `Cargo.toml`.

use std::io;
use std::path::PathBuf;

use gpui_kit::component::theme::{Theme, ThemeMode, ThemeRegistry};
use gpui_kit::*;

pub use crate::choice::{Appearance, DEFAULT_DARK, FILE, THEMES, Themes};

impl Appearance {
    /// Light or dark, in `window` now.
    pub fn mode(self, window: &Window) -> ThemeMode {
        match self {
            Appearance::Light => ThemeMode::Light,
            Appearance::Dark => ThemeMode::Dark,
            Appearance::System => match window.appearance() {
                WindowAppearance::Dark | WindowAppearance::VibrantDark => ThemeMode::Dark,
                _ => ThemeMode::Light,
            },
        }
    }
}

impl Themes {
    /// Shows the choice in `window`. See [`apply`].
    pub fn apply(&self, window: &mut Window, cx: &mut App) {
        apply(
            self.appearance,
            self.light.as_deref(),
            self.dark.as_deref(),
            window,
            cx,
        );
    }
}

/// The saved choice and where it is kept.
struct Saved {
    file: PathBuf,
    themes: Themes,
}

impl Global for Saved {}

/// Adds the themes to GPUI Kit's list and reads the user's choice from
/// `file` (`theme.json` in the app's data folder). Call once at start,
/// after `gpui_kit::init`.
///
/// When `file` does not exist yet, `legacy` gives the choice the app saved
/// elsewhere before it used dg-ui for this, if any, and it is written to
/// `file` at once.
pub fn init(file: impl Into<PathBuf>, legacy: impl FnOnce() -> Option<Themes>, cx: &mut App) {
    register(cx);
    let file = file.into();
    let themes = Themes::load_or(&file, legacy);
    cx.set_global(Saved { file, themes });
}

/// The user's choice, as [`init`] read it or [`save`] last kept it. The
/// default before `init`.
pub fn saved(cx: &App) -> Themes {
    cx.try_global::<Saved>()
        .map(|saved| saved.themes.clone())
        .unwrap_or_default()
}

/// Keeps `themes` as the user's choice and writes it to the file [`init`]
/// was given. It is kept for this run even if writing fails.
pub fn save(themes: Themes, cx: &mut App) -> io::Result<()> {
    let Some(saved) = cx.try_global::<Saved>() else {
        return Err(io::Error::other("dg_ui::theme::init was not called"));
    };
    let file = saved.file.clone();
    cx.set_global(Saved {
        file: file.clone(),
        themes: themes.clone(),
    });
    themes.save(&file)
}

/// Adds the themes to GPUI Kit's list, and makes GitHub Dark the dark
/// theme.
fn register(cx: &mut App) {
    // The file ships inside this crate; a test checks that it parses.
    let _ = ThemeRegistry::global_mut(cx).load_themes_from_str(THEMES);
    if let Some(dark) = ThemeRegistry::global(cx)
        .themes()
        .get(DEFAULT_DARK)
        .cloned()
    {
        Theme::global_mut(cx).dark_theme = dark;
    }
}

/// Shows `appearance` in `window`, with the light theme called `light` and
/// the dark one called `dark`. A name that is missing, or is not of that
/// mode, falls back to GPUI Kit's light theme or to GitHub Dark.
///
/// The font sizes stay as they were, so an app that scales its UI through
/// them keeps its scale.
pub fn apply(
    appearance: Appearance,
    light: Option<&str>,
    dark: Option<&str>,
    window: &mut Window,
    cx: &mut App,
) {
    let registry = ThemeRegistry::global(cx);
    let pick = |name: Option<&str>, fallback: Option<&str>, mode: ThemeMode| {
        [name, fallback]
            .into_iter()
            .flatten()
            .filter_map(|name| registry.themes().get(name))
            .find(|theme| theme.mode == mode)
            .cloned()
            .unwrap_or_else(|| registry.default_themes()[&mode].clone())
    };
    let light = pick(light, None, ThemeMode::Light);
    let dark = pick(dark, Some(DEFAULT_DARK), ThemeMode::Dark);
    let theme = Theme::global_mut(cx);
    let sizes = (theme.font_size, theme.mono_font_size);
    theme.light_theme = light;
    theme.dark_theme = dark;
    // Changing to the mode loads its theme, even when the mode is the same.
    Theme::change(appearance.mode(window), Some(window), cx);
    let theme = Theme::global_mut(cx);
    (theme.font_size, theme.mono_font_size) = sizes;
    window.refresh();
}

#[cfg(test)]
mod tests {
    use gpui_kit::component::theme::{ThemeMode, ThemeSet};

    #[test]
    fn the_themes_parse_with_both_modes_and_the_default_dark() {
        let set: ThemeSet = serde_json::from_str(super::THEMES).unwrap();
        assert!(set.themes.len() >= 10);
        assert!(set.themes.iter().any(|t| t.mode == ThemeMode::Light));
        let dark = set
            .themes
            .iter()
            .find(|t| t.name == super::DEFAULT_DARK)
            .unwrap();
        assert_eq!(dark.mode, ThemeMode::Dark);
    }
}
