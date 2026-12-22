# dg-app-kit

Shared release machinery and UI for Directive Games' Rust desktop apps (grit, periscope, model-viewer, winnow):

- **[`dg-update`](crates/dg-update)**: self-update from the app's GitHub releases. Windows: an Inno Setup installer. macOS: a disk image, swapped in at restart. Linux: a `.tar.gz` with `install.sh`. Every download is checked against the release's `SHA256SUMS.txt`, and checked again right before it is installed.
- **[`dg-ui`](crates/dg-ui)**: the UI the GPUI apps share: the colour themes, the theme button with its list (and the saved choice), and the update offer as a status-bar line. What the offer says at each step is `dg_update::Updater`'s, so an app on another UI (model-viewer's egui) says the same. The themes, the theme button and the update offer also come for egui apps, with the `egui` feature.
- **[`dg-dist`](crates/dg-dist)**: `cargo xtask dist`. It builds the release, stages it with the README, licences and third-party notices, signs it, notarizes it on macOS, and makes the installer under the name `dg-update` looks for.
- **GitHub Actions** in [`.github/actions`](.github/actions):
  - `apple-signing` imports the Developer ID certificate;
  - `inno-setup` makes sure a Windows runner has Inno Setup 6.7.4 or later (a newer `version` with its `sha256`), and sets `ISCC` to it. Older Setups pass Windows' RedirectionGuard on to the app they start after an update, which then cannot follow links or junctions the user made;
  - `check-version` checks that a tag matches `Cargo.toml` and that `CHANGELOG.md` has notes for it;
  - `publish-release` writes `SHA256SUMS.txt` and creates the GitHub release from `CHANGELOG.md`.

The design and the reasons for it are in `docs/shared-rust-crates-design.md` of the agent-skills repo. The `rust-desktop-app` skill sets up a new app that uses the kit.

## Use it in an app

Describe the app once, in a file both the app and its `xtask` include, `app-spec.rs` at the workspace root:

```rust
dg_update::app_spec! {
    name: "grit",                                         // release files: grit-<version>-windows-x64-setup.exe
    env: "GRIT",                                          // GRIT_DIST, GRIT_CHECK_UPDATES, GRIT_FAKE_VERSION, GRIT_SIGN
    bundle: "grit.app",                                   // the app on the macOS disk image
    inno_app_id: "{351F3F1B-F46E-4422-96C7-53A0D42D3C03}", // AppId in installer.iss, single braces
    legacy_suffixes: &["-macos-universal.dmg"],           // older release files still accepted
}
```

```rust
// in a GPUI app: the themes, and the status bar with the update line and the theme button
const SPEC: dg_update::AppSpec = include!("../../app-spec.rs");

// once, at start: the themes, and the choice saved in theme.json (or an older app's)
dg_ui::theme::init(data_dir.join(dg_ui::theme::FILE), || None, cx);
// once, at start: Ctrl (Cmd) with +, − and 0 size the UI, kept in zoom.json
dg_ui::zoom::init(data_dir.join(dg_ui::zoom::FILE), || None, cx);
// the app's own fixed sizes follow it: div().h(dg_ui::zoom::upx(28.))
// the main window opens where it was, maximized if it was, kept in window.json
let file = data_dir.join(dg_ui::window::FILE);
// WindowOptions { window_bounds: Some(dg_ui::window::bounds(&file, size(px(1280.), px(800.)), || None, cx)), .. }
// in the main view's new: dg_ui::window::keep(file, window, cx);
// in the main view: shows the saved choice, follows the system, saves a pick
let themes = cx.new(|cx| dg_ui::theme_button::ThemeButton::new(window, cx).in_status_bar());
let updates = cx.new(|cx| dg_ui::update::UpdateStatus::new(&SPEC, "Grit", cx));
// in render: dg_ui::status_bar::StatusBar::new(updates.clone()).child(...).theme(themes.clone())
// a "Check for Updates…" menu item sends dg_ui::update::CheckForUpdates
```

An app on another UI draws `dg_update::Updater::line()` itself, and passes the clicks to `Updater::run`. Without a UI, `dg_update::update_cli` is the `--update` flag.

```rust
// xtask/src/main.rs
const SPEC: dg_update::AppSpec = include!("../../app-spec.rs");

fn main() -> std::process::ExitCode {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    dg_dist::main(&dg_dist::Dist {
        spec: SPEC,
        title: "Grit",
        root,
        packages: &["grit"],
        windows: &["grit.exe"],
        linux: &[],
        linux_files: &[],
        licenses: &[],
        notices: None,
        commands: &[],
    })
}
```

The app keeps its own `platform/windows/installer.iss`, `platform/macos/bundle.sh`, `Info.plist` and READMEs. [`fixture/`](fixture) is a complete small example, which CI packages and installs on Windows, macOS and Linux.

## The contract with installed copies

Old copies of an app run their own old updater against new releases. These must not change for an app once it has shipped, or the change needs a fallback:

- the release file names (`AppSpec::asset_name`), and `SHA256SUMS.txt` in `sha256sum` format;
- the Inno Setup `AppId`, the install folder, `unins000.exe` beside the exe, and the `/RELAUNCH=yes` switch (plus any params the app passes, such as `/OPEN=`);
- the bundle name at the root of the disk image, and the Developer ID team that signs it;
- `install.sh --prefix` and `uninstall.sh` beside the Linux program;
- release tags `v<version>`; pre-releases and drafts are ignored;
- the error messages release workflows match: `no release has been published yet`, `rate limit`, `no download for this platform`.

A change to any of these is a breaking change of the kit.

## Develop

```powershell
cargo fmt --all
```

```powershell
cargo clippy --workspace --all-targets --locked -- -D warnings
```

```powershell
cargo test --workspace --locked
```

To try a change in an app before it is published, add this to the app's `Cargo.toml`, and don't commit it:

```toml
[patch.crates-io]
dg-update = { path = "../dg-app-kit/crates/dg-update" }
dg-dist = { path = "../dg-app-kit/crates/dg-dist" }
dg-ui = { path = "../dg-app-kit/crates/dg-ui" }
```

## Release

The crates share one version and are published together.

1. Set `version` in `[workspace.package]` and in the `dg-update` entry of `[workspace.dependencies]`, and add a `## <version> (<date>)` section to `CHANGELOG.md`.
2. Try the release in one app with `[patch.crates-io]`.
3. Push a `v<version>` tag. `publish.yml` runs the checks, then publishes `dg-update`, `dg-dist` and `dg-ui` with crates.io Trusted Publishing, and creates the GitHub release.

The first publish of each crate is done by hand with a crates.io token. After it, add the `directivegames/dg-app-kit-maintainers` team as owner (`cargo owner --add github:directivegames:dg-app-kit-maintainers <crate>`), and set up Trusted Publishing for `publish.yml` in each crate's settings.

## License

MIT OR Apache-2.0.
