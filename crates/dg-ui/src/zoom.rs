//! The size of the whole UI, the same in every app: Ctrl (Cmd on macOS) and
//! plus (or =) makes it larger, Ctrl and minus smaller, and Ctrl+0 puts it
//! back to 100%, in steps of 10% from 60% to 200%. The size is kept in the app's
//! `zoom.json`, and [`StatusBar`](crate::status_bar::StatusBar) shows it
//! when it is not 100%, as a button that puts it back.
//!
//! Call [`init`] once at start, after [`crate::theme::init`]. It binds the
//! keys and handles them in every window, so a view needs nothing of its
//! own.
//!
//! GPUI Kit sizes text and its controls in rems, from the theme's font size,
//! so the size is set through the theme's font sizes. An app's own fixed
//! sizes, such as row heights and column widths, go through [`upx`] so they
//! follow it.
//!
//! ```ignore
//! dg_ui::theme::init(dir.join(dg_ui::theme::FILE), || None, cx);
//! dg_ui::zoom::init(dir.join(dg_ui::zoom::FILE), || None, cx);
//! // In render:
//! div().h(dg_ui::zoom::upx(28.))
//! ```

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use gpui_kit::component::theme::Theme;
use gpui_kit::*;
use serde::{Deserialize, Serialize};

actions!(
    dg_ui,
    [
        /// Makes the UI one step larger.
        ZoomIn,
        /// Makes the UI one step smaller.
        ZoomOut,
        /// Puts the UI back to 100%.
        ZoomReset
    ]
);

/// The file the size is kept in, in the app's data folder.
pub const FILE: &str = "zoom.json";
/// The smallest size, 60%.
pub const MIN: f32 = 0.6;
/// The largest size, 200%.
pub const MAX: f32 = 2.0;
/// One step, 10%.
pub const STEP: f32 = 0.1;

/// The size as `f32` bits, so [`upx`] needs no context. The UI thread is
/// the only writer.
static SCALE: AtomicU32 = AtomicU32::new(0x3f80_0000); // 1.0

/// The keys for larger (three ways to type +), smaller and 100%. GPUI's
/// "secondary" modifier is not resolved by `KeyBinding::new`, so each
/// platform's own is named.
const KEYS: [&str; 5] = if cfg!(target_os = "macos") {
    ["cmd-=", "cmd-+", "cmd-shift-=", "cmd--", "cmd-0"]
} else {
    ["ctrl-=", "ctrl-+", "ctrl-shift-=", "ctrl--", "ctrl-0"]
};

/// The modifier the keys use, as the user sees it.
pub const MODIFIER: &str = if cfg!(target_os = "macos") {
    "Cmd"
} else {
    "Ctrl"
};

/// What is kept in [`FILE`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Kept {
    scale: f32,
}

impl Kept {
    fn load(file: &Path) -> Option<f32> {
        let text = fs::read_to_string(file).ok()?;
        let kept: Kept = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
        Some(clamp(kept.scale))
    }

    fn save(self, file: &Path) -> io::Result<()> {
        if let Some(dir) = file.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = file.with_extension("json.tmp");
        fs::write(&tmp, serde_json::to_string_pretty(&self)?)?;
        fs::rename(&tmp, file)
    }
}

/// Where the size is kept, and the theme's font sizes at 100%.
struct Zoom {
    file: PathBuf,
    font: Pixels,
    mono: Pixels,
}

impl Global for Zoom {}

/// `scale` rounded to a whole step and kept within [`MIN`] and [`MAX`]; 1.0
/// when it is not a number.
pub fn clamp(scale: f32) -> f32 {
    if !scale.is_finite() {
        return 1.;
    }
    // Whole tenths, so that steps up and back land exactly where they began.
    ((scale * 10.).round() / 10.).clamp(MIN, MAX)
}

/// Reads the size from `file` (`zoom.json` in the app's data folder), shows
/// it, binds Ctrl (Cmd) with +, − and 0, and handles them in every window.
/// Call once at start, after `gpui_kit::init` and [`crate::theme::init`],
/// before the first window opens.
///
/// When `file` does not exist yet, `legacy` gives the size the app saved
/// elsewhere before it used dg-ui for this, if any, and it is written to
/// `file` at once.
pub fn init(file: impl Into<PathBuf>, legacy: impl FnOnce() -> Option<f32>, cx: &mut App) {
    let file = file.into();
    let scale = match Kept::load(&file) {
        Some(scale) => scale,
        None => {
            let scale = legacy().map(clamp).unwrap_or(1.);
            if !file.exists() {
                // Best effort: the next change tries again.
                let _ = Kept { scale }.save(&file);
            }
            scale
        }
    };
    let theme = Theme::global(cx);
    let (font, mono) = (theme.font_size, theme.mono_font_size);
    cx.set_global(Zoom { file, font, mono });
    show(scale, cx);

    let [plus, plus2, plus3, minus, reset] = KEYS;
    cx.bind_keys([
        KeyBinding::new(plus, ZoomIn, None),
        KeyBinding::new(plus2, ZoomIn, None),
        KeyBinding::new(plus3, ZoomIn, None),
        KeyBinding::new(minus, ZoomOut, None),
        KeyBinding::new(reset, ZoomReset, None),
    ]);
    // A failed save keeps the size for this run.
    cx.on_action(|_: &ZoomIn, cx| {
        let _ = set(self::scale() + STEP, cx);
    });
    cx.on_action(|_: &ZoomOut, cx| {
        let _ = set(self::scale() - STEP, cx);
    });
    cx.on_action(|_: &ZoomReset, cx| {
        let _ = set(1., cx);
    });
}

/// Whether [`init`] was called.
pub fn is_on(cx: &App) -> bool {
    cx.has_global::<Zoom>()
}

/// The size; 1.0 is 100%.
pub fn scale() -> f32 {
    f32::from_bits(SCALE.load(Ordering::Relaxed))
}

/// `v` pixels at 100%, at the current size.
pub fn upx(v: f32) -> Pixels {
    px(v * scale())
}

/// Sets the size (see [`clamp`]), redraws every window and keeps it in the
/// file [`init`] was given. It is kept for this run even if writing fails.
pub fn set(scale: f32, cx: &mut App) -> io::Result<()> {
    let scale = clamp(scale);
    if scale == self::scale() {
        return Ok(());
    }
    show(scale, cx);
    match cx.try_global::<Zoom>() {
        Some(zoom) => Kept { scale }.save(&zoom.file),
        None => Err(io::Error::other("dg_ui::zoom::init was not called")),
    }
}

/// Shows `scale` in every window.
fn show(scale: f32, cx: &mut App) {
    SCALE.store(scale.to_bits(), Ordering::Relaxed);
    if let Some(zoom) = cx.try_global::<Zoom>() {
        let (font, mono) = (zoom.font, zoom.mono);
        let theme = Theme::global_mut(cx);
        theme.font_size = font * scale;
        theme.mono_font_size = mono * scale;
    }
    cx.refresh_windows();
}

#[cfg(test)]
mod tests {
    use super::{Kept, MAX, MIN, STEP, clamp};

    #[test]
    fn steps_land_on_whole_tenths_and_stop_at_the_ends() {
        let mut s = 1.;
        for _ in 0..5 {
            s = clamp(s + STEP);
        }
        assert_eq!(s, 1.5);
        for _ in 0..5 {
            s = clamp(s - STEP);
        }
        assert_eq!(s, 1.);
        assert_eq!(clamp(MAX + STEP), MAX);
        assert_eq!(clamp(MIN - STEP), MIN);
        assert_eq!(clamp(f32::NAN), 1.);
        assert_eq!(clamp(1.04), 1.);
    }

    #[test]
    fn the_size_is_kept_and_read_back_within_range() {
        let dir = std::env::temp_dir().join(format!("dg-ui-zoom-{}", std::process::id()));
        let file = dir.join(super::FILE);
        assert_eq!(Kept::load(&file), None);
        Kept { scale: 1.2 }.save(&file).unwrap();
        assert_eq!(Kept::load(&file), Some(1.2));
        std::fs::write(&file, "\u{feff}{\"scale\": 9}").unwrap();
        assert_eq!(Kept::load(&file), Some(MAX));
        std::fs::write(&file, "not json").unwrap();
        assert_eq!(Kept::load(&file), None);
        let _ = std::fs::remove_dir_all(dir);
    }
}
