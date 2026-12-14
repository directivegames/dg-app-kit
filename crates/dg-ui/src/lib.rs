//! The UI that Directive Games' GPUI desktop apps share, so that they look
//! and behave alike.
//!
//! - [`theme`]: the colour themes, with GitHub Dark as the dark theme, and
//!   the user's choice, kept in the app's `theme.json`.
//! - [`theme_button`]: the palette button and the list of themes it opens.
//! - [`update`]: the update offer, as a line for the status bar.
//! - [`status_bar`]: the status bar along the bottom of the window: the
//!   update offer at the left and the theme button at the right.
//! - [`zoom`]: the size of the whole UI, changed with Ctrl (Cmd) and + or −,
//!   and kept in the app's `zoom.json`.
//! - [`window`]: where the main window opens, where it was last time and
//!   maximized if it was, kept in the app's `window.json`.
//!
//! It is built on GPUI Kit, which the apps use too: an app moves to a new
//! GPUI Kit together with dg-ui.

pub mod status_bar;
pub mod theme;
pub mod theme_button;
pub mod update;
pub mod window;
pub mod zoom;
