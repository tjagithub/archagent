//! Runs a helper program (git, gh, tar, cargo) for the self-update.

use std::process::{Command, Stdio};

/// The first line of the program's output, or the program's name and the first line of its error.
pub(crate) fn run(cmd: &mut Command) -> Result<String, String> {
    let name = cmd.get_program().to_string_lossy().into_owned();
    let out = cmd.stdin(Stdio::null()).output().map_err(|e| format!("{name}: {e}"))?;
    let first = |b: &[u8]| String::from_utf8_lossy(b).lines().next().unwrap_or_default().trim().to_owned();
    let err = first(&out.stderr);
    match () {
        () if out.status.success() => Ok(first(&out.stdout)),
        () if err.starts_with(&format!("{name}:")) => Err(err),
        () => Err(format!("{name}: {err}")),
    }
}
