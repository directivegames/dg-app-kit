//! Where the main window opens, the same in every app: where it was when
//! the app last closed, at the same size, and maximized if it was. A place
//! that is no longer on any screen (a monitor was unplugged or moved) opens
//! in the middle of the main screen instead, at the size it had.
//!
//! The place is kept in the app's `window.json`. [`bounds`] reads it for
//! the window's options, and [`keep`] saves it as the window moves.
//!
//! ```ignore
//! let file = dir.join(dg_ui::window::FILE);
//! let options = WindowOptions {
//!     window_bounds: Some(dg_ui::window::bounds(&file, size(px(1280.), px(800.)), || None, cx)),
//!     ..Default::default()
//! };
//! // In the main view's `new`:
//! dg_ui::window::keep(file, window, cx);
//! ```

use std::cell::RefCell;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::*;
use serde::{Deserialize, Serialize};

/// The file the place is kept in, in the app's data folder.
pub const FILE: &str = "window.json";

/// The smallest size a kept place opens at, so a window saved tiny is still
/// usable.
pub const MIN_SIZE: (f32, f32) = (320., 240.);

/// How long the window must stay put before its place is saved, so a drag
/// writes the file once, not at every step.
const SETTLE: Duration = Duration::from_millis(500);

/// How much of the window must be on a screen for it to open there: enough
/// to see it and grab it.
const VISIBLE: f32 = 64.;

/// Where a window is, in GPUI's logical pixels: its place when not
/// maximized, and whether it is maximized (or full screen).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Place {
    /// The left edge.
    pub x: f32,
    /// The top edge.
    pub y: f32,
    /// The width, not maximized.
    pub width: f32,
    /// The height, not maximized.
    pub height: f32,
    /// Whether it is maximized or full screen.
    #[serde(default)]
    pub maximized: bool,
}

impl Place {
    /// The place kept in `file`, if it holds one that makes sense.
    pub fn load(file: &Path) -> Option<Place> {
        let text = fs::read_to_string(file).ok()?;
        let place: Place = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
        place.is_sane().then_some(place)
    }

    /// Writes the place to `file`, whole or not at all.
    pub fn save(&self, file: &Path) -> io::Result<()> {
        if let Some(dir) = file.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = file.with_extension("json.tmp");
        fs::write(&tmp, serde_json::to_string_pretty(self)?)?;
        fs::rename(&tmp, file)
    }

    /// Where `window` is now. `None` while it is minimized, which has no
    /// place worth keeping.
    pub fn of(window: &Window) -> Option<Place> {
        if window.viewport_size().width <= px(0.) {
            return None;
        }
        let (bounds, maximized) = match window.window_bounds() {
            WindowBounds::Windowed(bounds) => (bounds, false),
            WindowBounds::Maximized(bounds) | WindowBounds::Fullscreen(bounds) => (bounds, true),
        };
        let place = Place {
            x: f32::from(bounds.origin.x),
            y: f32::from(bounds.origin.y),
            width: f32::from(bounds.size.width),
            height: f32::from(bounds.size.height),
            maximized,
        };
        place.is_sane().then_some(place)
    }

    /// Finite, with a size, and not Windows' far-off place for a minimized
    /// window.
    fn is_sane(&self) -> bool {
        [self.x, self.y, self.width, self.height]
            .iter()
            .all(|n| n.is_finite() && n.abs() < 30_000.)
            && self.width > 0.
            && self.height > 0.
    }

    fn bounds(&self) -> Bounds<Pixels> {
        Bounds::new(
            point(px(self.x), px(self.y)),
            size(
                px(self.width.max(MIN_SIZE.0)),
                px(self.height.max(MIN_SIZE.1)),
            ),
        )
    }
}

/// Whether enough of `bounds` is on one of `screens` to see and grab it.
fn on_screen(bounds: Bounds<Pixels>, screens: &[Bounds<Pixels>]) -> bool {
    screens.iter().any(|screen| {
        let seen = screen.intersect(&bounds).size;
        let need = |whole: Pixels| px(VISIBLE).min(whole);
        seen.width >= need(bounds.size.width) && seen.height >= need(bounds.size.height)
    })
}

/// The bounds for the window's options: the place kept in `file`, or the
/// middle of the main screen at `default` size the first time.
///
/// When `file` does not exist yet, `legacy` gives the place the app saved
/// elsewhere before it used dg-ui for this, if any, and it is written to
/// `file` at once.
pub fn bounds(
    file: &Path,
    default: Size<Pixels>,
    legacy: impl FnOnce() -> Option<Place>,
    cx: &App,
) -> WindowBounds {
    let kept = Place::load(file).or_else(|| {
        let place = legacy().filter(Place::is_sane)?;
        if !file.exists() {
            // Best effort: the next move tries again.
            let _ = place.save(file);
        }
        Some(place)
    });
    let Some(place) = kept else {
        return WindowBounds::Windowed(Bounds::centered(None, default, cx));
    };
    let mut bounds = place.bounds();
    let screens: Vec<_> = cx.displays().iter().map(|d| d.bounds()).collect();
    if !on_screen(bounds, &screens) {
        bounds = Bounds::centered(None, bounds.size, cx);
    }
    if place.maximized {
        WindowBounds::Maximized(bounds)
    } else {
        WindowBounds::Windowed(bounds)
    }
}

/// Keeps where `window` is in `file`: once it has stayed put for a moment
/// after moving or resizing, and when the app quits. Call once, from the
/// `new` of the window's main view.
pub fn keep<V: 'static>(file: impl Into<PathBuf>, window: &mut Window, cx: &mut Context<V>) {
    let file = file.into();
    let pending: Rc<RefCell<Option<Place>>> = Rc::default();
    let timer: Rc<RefCell<Option<Task<()>>>> = Rc::default();
    cx.observe_window_bounds(window, {
        let (pending, file) = (pending.clone(), file.clone());
        move |_, window, cx| {
            let Some(place) = Place::of(window) else {
                return;
            };
            *pending.borrow_mut() = Some(place);
            let (pending, file) = (pending.clone(), file.clone());
            *timer.borrow_mut() = Some(cx.spawn(async move |_, cx| {
                cx.background_executor().timer(SETTLE).await;
                if let Some(place) = pending.borrow_mut().take() {
                    // A failed save only loses the place; the next move tries again.
                    let _ = place.save(&file);
                }
            }));
        }
    })
    .detach();
    // A move just before quitting is saved too.
    cx.on_app_quit(move |_, _| {
        if let Some(place) = pending.borrow_mut().take() {
            let _ = place.save(&file);
        }
        async {}
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use std::fs;

    use gpui_kit::{Bounds, Pixels, point, px, size};

    use super::{FILE, MIN_SIZE, Place, on_screen};

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(w), px(h)))
    }

    #[test]
    fn a_place_is_kept_and_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("sub").join(FILE);
        let place = Place {
            x: -1200.,
            y: 40.5,
            width: 1000.,
            height: 700.,
            maximized: true,
        };
        place.save(&file).unwrap();
        assert_eq!(Place::load(&file), Some(place));
    }

    #[test]
    fn a_place_that_makes_no_sense_is_not_read() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(FILE);
        for text in [
            "not json",
            r#"{"x": 0, "y": 0, "width": 0, "height": 500}"#,
            r#"{"x": -32000, "y": -32000, "width": 160, "height": 28}"#,
        ] {
            fs::write(&file, text).unwrap();
            assert_eq!(Place::load(&file), None, "{text}");
        }
        // Saved by an editor with a byte-order mark, and without `maximized`.
        fs::write(
            &file,
            "\u{feff}{\"x\": 10, \"y\": 20, \"width\": 800, \"height\": 600}",
        )
        .unwrap();
        assert_eq!(
            Place::load(&file).map(|p| (p.x, p.maximized)),
            Some((10., false))
        );
    }

    #[test]
    fn a_window_mostly_off_every_screen_is_not_on_screen() {
        let screens = [rect(0., 0., 1920., 1080.), rect(1920., 0., 2560., 1440.)];
        assert!(on_screen(rect(100., 100., 800., 600.), &screens));
        // Across the line between the two screens.
        assert!(on_screen(rect(1800., 100., 800., 600.), &screens));
        // On the second screen's far right, a strip still showing.
        assert!(on_screen(rect(4400., 100., 800., 600.), &screens));
        // A screen that was unplugged.
        assert!(!on_screen(rect(-2000., 100., 800., 600.), &screens));
        // Only a sliver left on screen.
        assert!(!on_screen(
            rect(1900. + 2560. - 10., 100., 800., 600.),
            &screens
        ));
        assert!(!on_screen(rect(100., 1070., 800., 600.), &screens));
    }

    #[test]
    fn a_tiny_place_opens_at_the_smallest_size() {
        let place = Place {
            x: 0.,
            y: 0.,
            width: 50.,
            height: 20.,
            maximized: false,
        };
        assert_eq!(place.bounds().size, size(px(MIN_SIZE.0), px(MIN_SIZE.1)));
    }
}
