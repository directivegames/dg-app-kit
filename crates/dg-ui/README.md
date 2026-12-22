# dg-ui

The UI that Directive Games' desktop apps share. Most of it is for GPUI apps, on [GPUI Kit](https://crates.io/crates/gpui-kit); the themes, the theme button and the update offer also come [for egui apps](#egui-apps).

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

## egui apps

The same themes, list, `theme.json` and update offer, without GPUI:

```toml
dg-ui = { version = "0.8", default-features = false, features = ["egui"] }
```

- **`egui_theme`**: the themes as egui colours. egui's own widgets get them; for what the app draws itself, `egui_theme::current(ctx)` gives the theme on screen, with its colours by what they are for.
- **`egui_theme_button`**: the palette button and its list.
- **`egui_update`**: the update offer as a line for the status bar. `UpdateStatus` holds the updater and does what the buttons say; `update_line` draws a line alone, also in a web version.

```rust
use dg_ui::egui_theme_button::{ThemeButton, ThemeEvent};
use dg_ui::egui_update::{UpdateEvent, UpdateStatus};

// Once, at start: shows the saved choice.
let mut themes = ThemeButton::new(data_dir.join(dg_ui::egui_theme::FILE), || None, &ctx).in_status_bar();
let updates = UpdateStatus::new(&SPEC, "My App", &ctx);

// Every frame, at the left and at the right of the status bar:
if let Some(ThemeEvent::SaveFailed(text)) = themes.show(ui) { /* tell the user */ }
if let Some(UpdateEvent::Restart) = updates.show(ui) {
    // Ask about unsaved work, then quit if this says so:
    updates.restart(&dg_update::Setup::default(), &[]);
}
```

While `themes.is_open()`, leave the arrow keys, Enter and Escape to the list. An app that runs egui without eframe also has to do three things for its window:

- pass `ViewportCommand::SetTheme` from egui's output on to the window, so the title bar matches;
- give egui the system's light or dark setting (`RawInput::system_theme`) at start, so Match the system is right from the first frame;
- if it draws only when something happens, wake the window from `Context::set_request_repaint_callback`, so the update offer shows when it changes.

A browser has no files: use `ThemeButton::with_store` and keep the choice where the app keeps the rest.

See the [dg-app-kit README](https://github.com/directivegames/dg-app-kit) for the whole setup.

License: MIT OR Apache-2.0.
