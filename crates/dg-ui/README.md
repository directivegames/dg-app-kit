# dg-ui

The UI that Directive Games' GPUI desktop apps share, on [GPUI Kit](https://crates.io/crates/gpui-kit):

- **`theme`**: the colour themes (GitHub Dark and Light, One Dark, Dracula, Nord, Solarized and more), with GitHub Dark as the dark theme, and the user's choice, kept in `theme.json` in the app's data folder.
- **`theme_button`**: the palette button and the list it opens: Match the system, then every light and dark theme, shown as the arrow keys reach them. It shows the saved choice, follows the system, and saves what the user picks. An app can add sections of its own.
- **`update`**: the update offer from [`dg-update`](https://crates.io/crates/dg-update), as a line for the status bar: the version and Check for updates, then what was found, the download, and Restart to update. Every app says the same thing at each step.
- **`status_bar`**: the status bar along the bottom of the window, laid out the same in every app: the update offer at the left, the app's own items after it, the UI size when it is not 100%, and the theme button at the right.
- **`zoom`**: the size of the whole UI, the same in every app: Ctrl (Cmd on macOS) with + or = larger, with − smaller, and with 0 back to 100%, in 10% steps from 60% to 200%, kept in `zoom.json`. `upx` sizes the app's own fixed lengths with it.
- **`window`**: where the main window opens, the same in every app: where it was when the app last closed, at that size, and maximized if it was, kept in `window.json`. A place on a screen that is gone opens in the middle of the main screen.

```rust
use gpui_kit::*;

fn main() {
    gpui_kit::application().run(|cx| {
        gpui_kit::init(cx);
        dg_ui::theme::init(data_dir.join(dg_ui::theme::FILE), || None, cx);
        dg_ui::zoom::init(data_dir.join(dg_ui::zoom::FILE), || None, cx);
        let file = data_dir.join(dg_ui::window::FILE);
        // WindowOptions { window_bounds: Some(dg_ui::window::bounds(&file, size(px(1280.), px(800.)), || None, cx)), .. },
        // and in the main view's new: dg_ui::window::keep(file, window, cx).
        // In the main view: cx.new(|cx| dg_ui::theme_button::ThemeButton::new(window, cx).in_status_bar())
        // and cx.new(|cx| dg_ui::update::UpdateStatus::new(&SPEC, "Grit", cx)), then in render
        // dg_ui::status_bar::StatusBar::new(updates).theme(themes).
    });
}
```

See the [dg-app-kit README](https://github.com/directivegames/dg-app-kit) for the whole setup.

License: MIT OR Apache-2.0.
