//! The UI that Directive Games' desktop apps share, so that they look and
//! behave alike. Most apps are built on GPUI, some on egui; each picks its
//! own with a cargo feature.
//!
//! With `gpui`, which is on by default:
//!
//! - `theme`: the colour themes, with GitHub Dark as the dark theme, and
//!   the user's choice, kept in the app's `theme.json`.
//! - `theme_button`: the palette button and the list of themes it opens.
//! - `update`: the update offer, as a line for the status bar.
//! - `status_bar`: the status bar along the bottom of the window: the
//!   update offer at the left and the theme button at the right.
//! - `zoom`: the size of the whole UI, changed with Ctrl (Cmd) and + or −,
//!   and kept in the app's `zoom.json`.
//! - `window`: where the main window opens, where it was last time and
//!   maximized if it was, kept in the app's `window.json`.
//!
//! It is built on GPUI Kit, which the apps use too: an app moves to a new
//! GPUI Kit together with dg-ui.
//!
//! With `egui` (and `default-features = false`, to leave GPUI out):
//!
//! - `egui_theme`: the same themes and the same saved choice.
//! - `egui_theme_button`: the same button and list.
//! - `egui_update`: the same update offer.

#[cfg(any(feature = "gpui", feature = "egui"))]
mod choice;
#[cfg(feature = "egui")]
pub mod egui_theme;
#[cfg(feature = "egui")]
pub mod egui_theme_button;
#[cfg(feature = "egui")]
pub mod egui_update;
#[cfg(any(feature = "gpui", feature = "egui"))]
mod list;
#[cfg(feature = "gpui")]
pub mod status_bar;
#[cfg(feature = "gpui")]
pub mod theme;
#[cfg(feature = "gpui")]
pub mod theme_button;
#[cfg(feature = "gpui")]
pub mod update;
#[cfg(feature = "gpui")]
pub mod window;
#[cfg(feature = "gpui")]
pub mod zoom;
