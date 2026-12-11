//! `cargo xtask dist` for the fixture app.

use std::path::Path;
use std::process::ExitCode;

const SPEC: dg_update::AppSpec = include!("../../app-spec.rs");

fn main() -> ExitCode {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask lives in the workspace root");
    dg_dist::main(&dg_dist::Dist {
        spec: SPEC,
        title: "Hello",
        root,
        packages: &["hello"],
        windows: &["hello.exe"],
        linux: &["hello"],
        linux_files: &[("platform/linux/install.sh", "install.sh")],
        licenses: &[],
        notices: Some(dg_dist::Notices {
            shipped: &["hello"],
            extras: None,
        }),
        commands: &[],
    })
}
