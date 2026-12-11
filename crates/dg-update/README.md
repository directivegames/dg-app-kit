# dg-update

Self-update for desktop apps from their GitHub releases.

- **Windows:** runs the release's Inno Setup installer silently, for the same user or all users as before, and can start the app again afterwards.
- **macOS:** mounts the release's disk image and replaces the app bundle at restart, with a rollback if anything fails.
- **Linux:** unpacks the release's `.tar.gz` and runs its `install.sh` for the same prefix.

Every download is checked against the release's `SHA256SUMS.txt`, and checked again right before it is installed. Only https is used, redirects included. Only copies put in place by the installer update themselves. Only builds made by `cargo xtask dist` (which sets `<ENV>_DIST`) check for updates.

```rust
const SPEC: dg_update::AppSpec = dg_update::app_spec! {
    name: "grit",
    env: "GRIT",
    bundle: "grit.app",
    inno_app_id: "{351F3F1B-F46E-4422-96C7-53A0D42D3C03}",
};

fn main() {
    if std::env::args().any(|a| a == "--update") {
        if let Err(err) = dg_update::update_cli(&SPEC) {
            eprintln!("{err}");
        }
    }
}
```

Release files are named `<name>-<version>-<platform>` plus `-setup.exe`, `.dmg` or `.tar.gz`, as [`dg-dist`](https://crates.io/crates/dg-dist) makes them. See the [dg-app-kit README](https://github.com/directivegames/dg-app-kit) for the whole setup and the contract with installed copies.

Without the default `client` feature, and on wasm32, the crate holds only `AppSpec` and `Platform`, for packaging tools.

License: MIT OR Apache-2.0.
