//! The colour themes the apps share: GitHub Dark and Light, One Dark Pro,
//! Dracula, Nord, Solarized and more, on top of GPUI Kit's own light and
//! dark themes. GitHub Dark is the dark theme unless the app picks another.
//!
//! Call [`register`] once at start, and [`apply`] whenever the window opens
//! or the user picks another theme.
//!
//! The colours are copied from each theme's published VS Code theme file by
//! `gen_themes.py`, beside this crate's `Cargo.toml`.

use gpui_kit::component::theme::{Theme, ThemeMode, ThemeRegistry};
use gpui_kit::*;

/// The themes, as a GPUI Kit theme set.
pub const THEMES: &str = include_str!("../themes.json");

/// The dark theme unless the app picks another.
pub const DEFAULT_DARK: &str = "GitHub Dark";

/// Whether the window is light or dark.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Appearance {
    /// As the system is: light or dark.
    #[default]
    System,
    /// Always light.
    Light,
    /// Always dark.
    Dark,
}

impl Appearance {
    /// Every choice, in the order a menu lists them.
    pub const ALL: [Appearance; 3] = [Appearance::System, Appearance::Light, Appearance::Dark];

    /// The choice's name in a menu.
    pub fn label(self) -> &'static str {
        match self {
            Appearance::System => "Match the system",
            Appearance::Light => "Light",
            Appearance::Dark => "Dark",
        }
    }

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

/// Adds the themes to GPUI Kit's list, and makes GitHub Dark the dark
/// theme. Call once at start, after `gpui_kit::init`.
pub fn register(cx: &mut App) {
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
/// A theme change puts back the theme's font size, so an app that scales
/// its UI sets the size again afterwards.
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
    theme.light_theme = light;
    theme.dark_theme = dark;
    // Changing to the mode loads its theme, even when the mode is the same.
    Theme::change(appearance.mode(window), Some(window), cx);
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
