//! The repository's own tasks. `cargo xtask features` writes docs/FEATURES.md from the command
//! registry (src/workspaces/viewer/commands); `cargo xtask features --check` fails when the file
//! differs from it.
//!
//! The registry uses the window's types, which only Medley's own build compiles from the .slint
//! files, so the task runs Medley's `features_file` test instead of building the registry a
//! second time: with `MEDLEY_WRITE_FEATURES` set the test writes the file, without it the test
//! fails when the file is stale. The test never writes when `CI` is set, so a plain test run on a
//! build server only checks; this task clears `CI` when asked to write, since writing is then
//! what was asked for.

use std::path::Path;
use std::process::{Command, ExitCode, Stdio};

/// Medley's test that writes or checks docs/FEATURES.md.
const TEST: &str = "workspaces::viewer::commands::tests::the_features_file_is_current";

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let check = match arguments.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["features"] => false,
        ["features", "--check"] => true,
        _ => {
            eprintln!("usage: cargo xtask features [--check]");
            return ExitCode::from(2);
        }
    };
    // The repository, one folder above this crate.
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = manifest.parent().unwrap_or(manifest);
    // The cargo that runs this task, else the first one on the path.
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut test = Command::new(cargo);
    test.current_dir(root)
        .args(["test", "--quiet", "--package", "medley", "--bin", "medley"])
        .args(["--", "--exact", TEST]);
    if check {
        test.env_remove("MEDLEY_WRITE_FEATURES");
    } else {
        test.env("MEDLEY_WRITE_FEATURES", "1").env_remove("CI");
    }
    // Cargo's own progress shows as it builds; the test's report is read for its count.
    let output = match test.stderr(Stdio::inherit()).output() {
        Ok(output) => output,
        Err(error) => {
            eprintln!("could not run cargo: {error}");
            return ExitCode::FAILURE;
        }
    };
    let stdout = String::from_utf8_lossy(&output.stdout);
    eprint!("{stdout}");
    // A filter that matches nothing passes too: the test must have run.
    if !stdout.contains(" 1 passed") {
        eprintln!("the test {TEST} did not run and pass");
        return ExitCode::FAILURE;
    }
    if output.status.success() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
