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

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use gpui_kit::component::theme::{Theme, ThemeMode, ThemeRegistry};
use gpui_kit::*;
use serde::{Deserialize, Serialize};

/// The themes, as a GPUI Kit theme set.
pub const THEMES: &str = include_str!("../themes.json");

/// The dark theme unless the user picks another.
pub const DEFAULT_DARK: &str = "GitHub Dark";

/// The file the choice is kept in, in the app's data folder.
pub const FILE: &str = "theme.json";

/// Whether the window is light or dark.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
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

    /// `system`, `light` or `dark`, as an app may have saved it before it
    /// used [`init`]. `None` for anything else.
    pub fn parse(text: &str) -> Option<Appearance> {
        match text.trim() {
            "system" => Some(Appearance::System),
            "light" => Some(Appearance::Light),
            "dark" => Some(Appearance::Dark),
            _ => None,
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

/// The user's choice: light, dark or as the system, and which light and
/// which dark theme.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Themes {
    /// Light, dark, or as the system is.
    pub appearance: Appearance,
    /// The light theme by name; `None` is GPUI Kit's light theme.
    pub light: Option<String>,
    /// The dark theme by name; `None` is GitHub Dark.
    pub dark: Option<String>,
}

impl Themes {
    /// The choice saved in `file`, or `None` if there is none or it cannot
    /// be read.
    pub fn load(file: &Path) -> Option<Themes> {
        let text = fs::read_to_string(file).ok()?;
        // Notepad and PowerShell on Windows start UTF-8 files with a BOM.
        serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
    }

    /// Writes the choice to `file`, replacing it in one step.
    pub fn save(&self, file: &Path) -> io::Result<()> {
        if let Some(dir) = file.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = file.with_extension("json.tmp");
        fs::write(&tmp, serde_json::to_string_pretty(self)?)?;
        fs::rename(&tmp, file)
    }

    /// The choice after picking the theme called `name`: that theme, always
    /// light or always dark as it is.
    pub fn picking(&self, name: &str, dark: bool) -> Themes {
        let mut themes = self.clone();
        if dark {
            themes.dark = Some(name.to_string());
            themes.appearance = Appearance::Dark;
        } else {
            themes.light = Some(name.to_string());
            themes.appearance = Appearance::Light;
        }
        themes
    }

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
    let themes = match Themes::load(&file) {
        Some(themes) => themes,
        None => {
            let themes = legacy().unwrap_or_default();
            if !file.exists() {
                // Best effort: the next pick tries again and says if it fails.
                let _ = themes.save(&file);
            }
            themes
        }
    };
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

    use super::{Appearance, Themes};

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

    #[test]
    fn the_choice_is_saved_and_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("sub").join(super::FILE);
        assert_eq!(Themes::load(&file), None);
        let themes = Themes::default().picking("Nord", true);
        assert_eq!(themes.appearance, Appearance::Dark);
        assert_eq!(themes.dark.as_deref(), Some("Nord"));
        themes.save(&file).unwrap();
        assert_eq!(Themes::load(&file), Some(themes));
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("\"appearance\": \"dark\""), "{text}");
    }

    #[test]
    fn picking_a_light_theme_keeps_the_dark_one() {
        let themes = Themes::default()
            .picking("Nord", true)
            .picking("GitHub Light", false);
        assert_eq!(themes.appearance, Appearance::Light);
        assert_eq!(themes.light.as_deref(), Some("GitHub Light"));
        assert_eq!(themes.dark.as_deref(), Some("Nord"));
    }

    #[test]
    fn missing_fields_and_old_names_read_sensibly() {
        let themes: Themes = serde_json::from_str(r#"{"dark":"Nord"}"#).unwrap();
        assert_eq!(themes.appearance, Appearance::System);
        assert_eq!(Appearance::parse(" dark\n"), Some(Appearance::Dark));
        assert_eq!(Appearance::parse("github-dark"), None);
    }
}
