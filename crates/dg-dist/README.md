# dg-dist

`cargo xtask dist` for desktop apps that update with [`dg-update`](https://crates.io/crates/dg-update).

It builds the release with `<ENV>_DIST=1`, stages it with the README, licences and third-party notices (`cargo xtask notices`), and makes the installer for this platform:

- **Windows:** signs each exe and DLL with the command in `<ENV>_SIGN`, then compiles the app's `platform/windows/installer.iss` with Inno Setup 6.
- **macOS:** runs the app's `platform/macos/bundle.sh` and makes a disk image. With a Developer ID `SIGN_IDENTITY` and `APPLE_ID`, `APPLE_TEAM_ID` and `APPLE_APP_SPECIFIC_PASSWORD`, it signs the image and has Apple notarize the app and the image.
- **Linux:** a `.tar.gz` of the staged folder with the app's `install.sh`.

The installer gets the name `dg-update` looks for, and `cargo xtask dist` fails if it does not.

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

See the [dg-app-kit README](https://github.com/directivegames/dg-app-kit) for the whole setup.

License: MIT OR Apache-2.0.
