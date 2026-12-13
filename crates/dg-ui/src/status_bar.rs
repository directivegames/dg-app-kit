//! The status bar along the bottom of the window, laid out the same in every
//! app: the update offer at the left, then what the app has to say, and the
//! theme button at the right. When the UI is not at 100% (see
//! [`crate::zoom`]), its size shows before the theme button, as a button
//! that puts it back.
//!
//! ```ignore
//! let updater = cx.new(|cx| UpdateStatus::new(&SPEC, "Grit", cx));
//! let themes = cx.new(|cx| ThemeButton::new(window, cx).in_status_bar());
//! // In render:
//! StatusBar::new(self.updater.clone())
//!     .child(div().truncate().child(status))
//!     .theme(self.themes.clone())
//! ```

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::theme_button::ThemeButton;
use crate::update::UpdateStatus;
use crate::zoom;

/// The status bar: [`UpdateStatus`] first, the app's own items after it,
/// [`StatusBar::end_child`] items at the right, then the UI size when it is
/// not 100%, and the theme button last.
#[derive(IntoElement)]
pub struct StatusBar {
    update: Entity<UpdateStatus>,
    items: Vec<AnyElement>,
    end: Vec<AnyElement>,
    theme: Option<Entity<ThemeButton>>,
    background: bool,
}

impl StatusBar {
    /// A bar with the update offer at its left.
    pub fn new(update: Entity<UpdateStatus>) -> Self {
        Self {
            update,
            items: Vec::new(),
            end: Vec::new(),
            theme: None,
            background: true,
        }
    }

    /// Adds an item after the update offer, such as what the app is doing.
    /// The items share the space left and are cut short when it runs out.
    pub fn child(mut self, item: impl IntoElement) -> Self {
        self.items.push(item.into_any_element());
        self
    }

    /// Adds an item at the right, before the theme button.
    pub fn end_child(mut self, item: impl IntoElement) -> Self {
        self.end.push(item.into_any_element());
        self
    }

    /// Puts the theme button at the right end. Make it with
    /// [`ThemeButton::in_status_bar`], so it is the bar's size and its list
    /// opens upwards.
    pub fn theme(mut self, button: Entity<ThemeButton>) -> Self {
        self.theme = Some(button);
        self
    }

    /// Leaves the bar unpainted, for an app that draws its own frame behind
    /// it (grit's skins). The border stays.
    pub fn transparent(mut self) -> Self {
        self.background = false;
        self
    }
}

impl RenderOnce for StatusBar {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let scale = zoom::scale();
        let zoomed = zoom::is_on(cx) && scale != 1.;
        let theme = cx.theme();
        h_flex()
            .flex_none()
            .w_full()
            .min_h(rems(1.75))
            .gap_3()
            .px_3()
            .py_0p5()
            .border_t_1()
            .border_color(theme.status_bar_border)
            .when(self.background, |bar| bar.bg(theme.status_bar))
            .text_xs()
            .text_color(theme.muted_foreground)
            .child(div().flex_shrink(1.).min_w_0().child(self.update))
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_3()
                    .overflow_hidden()
                    .children(self.items),
            )
            .children(self.end)
            .when(zoomed, |bar| {
                bar.child(
                    Button::new("dg-ui-zoom")
                        .label(format!("{:.0}%", scale * 100.))
                        .ghost()
                        .xsmall()
                        .tooltip(format!(
                            "UI size ({m} + and {m} −). Click for 100%.",
                            m = zoom::MODIFIER
                        ))
                        .on_click(|_, _, cx| {
                            // A failed save keeps the size for this run.
                            let _ = zoom::set(1., cx);
                        }),
                )
            })
            .children(self.theme)
    }
}
