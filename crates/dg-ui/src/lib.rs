//! The UI that Directive Games' GPUI desktop apps share, so that they look
//! and behave alike.
//!
//! - [`theme`]: the colour themes, with GitHub Dark as the dark theme, and
//!   the user's choice, kept in the app's `theme.json`.
//! - [`theme_button`]: the palette button and the list of themes it opens.
//! - [`update`]: the update offer, as a line for the status bar.
//!
//! It is built on GPUI Kit, which the apps use too: an app moves to a new
//! GPUI Kit together with dg-ui.

pub mod theme;
pub mod theme_button;
pub mod update;
