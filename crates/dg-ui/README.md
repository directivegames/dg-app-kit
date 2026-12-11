# dg-ui

The UI that Directive Games' GPUI desktop apps share, on [GPUI Kit](https://crates.io/crates/gpui-kit):

- **`theme`**: the colour themes (GitHub Dark and Light, One Dark, Dracula, Nord, Solarized and more), with GitHub Dark as the dark theme, and a System, Light or Dark choice.
- **`update`**: the update offer from [`dg-update`](https://crates.io/crates/dg-update), as a line for the status bar: the version and Check for updates, then what was found, the download, and Restart to update. Every app says the same thing at each step.

```rust
use gpui_kit::*;

fn main() {
    gpui_kit::application().run(|cx| {
        gpui_kit::init(cx);
        dg_ui::theme::register(cx);
        // In the window: dg_ui::theme::apply(dg_ui::theme::Appearance::System, None, None, window, cx);
        // and a status bar with cx.new(|cx| dg_ui::update::UpdateStatus::new(&SPEC, "Grit", cx)).
    });
}
```

See the [dg-app-kit README](https://github.com/directivegames/dg-app-kit) for the whole setup.

License: MIT OR Apache-2.0.
