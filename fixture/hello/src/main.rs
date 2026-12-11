//! `hello --version` and `hello --update`, for the kit's CI.

use std::process::ExitCode;

const SPEC: dg_update::AppSpec = include!("../../app-spec.rs");

fn main() -> ExitCode {
    match std::env::args().nth(1).as_deref() {
        Some("--version") => {
            println!("hello {}", SPEC.version);
            println!("checks updates: {}", SPEC.checks_enabled());
            ExitCode::SUCCESS
        }
        Some("--update") => match dg_update::update_cli(&SPEC) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("hello: {err}");
                ExitCode::FAILURE
            }
        },
        _ => {
            println!("Hello from the dg-app-kit fixture.");
            ExitCode::SUCCESS
        }
    }
}
