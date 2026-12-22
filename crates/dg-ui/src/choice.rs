//! What the GPUI and egui themes have in common: the colours' file, and the
//! user's choice and how it is kept. `theme` and
//! `egui_theme` give these to the apps.

use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// The themes, as a GPUI Kit theme set. The egui apps read the same file.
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
    /// used dg-ui. `None` for anything else.
    pub fn parse(text: &str) -> Option<Appearance> {
        match text.trim() {
            "system" => Some(Appearance::System),
            "light" => Some(Appearance::Light),
            "dark" => Some(Appearance::Dark),
            _ => None,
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
    /// The light theme by name; `None` is GPUI Kit's light theme, or GitHub
    /// Light in an egui app.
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

    /// The choice saved in `file`. When `file` does not exist yet, what
    /// `legacy` gives, written to `file` at once.
    pub(crate) fn load_or(file: &Path, legacy: impl FnOnce() -> Option<Themes>) -> Themes {
        Themes::load(file).unwrap_or_else(|| {
            let themes = legacy().unwrap_or_default();
            if !file.exists() {
                // Best effort: the next pick tries again and says if it fails.
                let _ = themes.save(file);
            }
            themes
        })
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
}

#[cfg(test)]
mod tests {
    use super::{Appearance, Themes};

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
