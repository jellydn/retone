//! Pi adapter: `pi -p --no-session` with every tool, extension and context file turned off.
//! Spike S6: Pi 1.5.2 wrote nothing under `~/.pi/agent` in 5 of 5 runs.

use super::cli::{self, Run, WorkDir};
use super::{Cancel, ErrorKind, Failure, Outcome};
use std::ffi::OsString;
use std::path::Path;

/// Versions that passed `scripts/cli-history-check.sh`. Add one only after the check passes.
pub const VERIFIED: &[&str] = &["1.5.2", "1.6.0", "1.6.1", "1.7.0"];

/// `verified` is [`VERIFIED`] in the app; only `retone --cli-check` passes the installed version, to test it.
/// `prompt` goes on stdin; `text` is the selection, for the answer cap and redaction.
pub fn rewrite(
    verified: &[&str],
    program: &Path,
    model: &str,
    prompt: String,
    text: &str,
    cancel: &Cancel,
    home: &Path,
) -> Outcome {
    let fail = |error: Failure| Outcome { answer: Err(error), wrote_files: None };
    if let Err(error) = cli::check_model("Pi", model) {
        return fail(Failure::new(ErrorKind::Setup, error));
    }
    let Ok(workdir) = WorkDir::new() else { return fail(Failure::new(ErrorKind::Other, t!("provider.temp_folder"))) };
    let args = [
        "-p",
        "--no-session",
        "--no-tools",
        "--no-extensions",
        "--no-skills",
        "--no-prompt-templates",
        "--no-context-files",
        // Rewrites need no reasoning, and models without thinking refuse a thinking level.
        "--thinking",
        "off",
        "--model",
    ];
    let mut args: Vec<OsString> = args.iter().map(OsString::from).collect();
    args.push(model.into());
    let run = Run {
        name: "Pi",
        program,
        verified,
        args,
        envs: vec![("PI_OFFLINE", "1".into())],
        data_dirs: vec![home.join(".pi/agent/sessions")],
        stdin: prompt,
    };
    cli::execute(run, &workdir, text, cancel, home)
}

/// The model IDs `pi --list-models` prints, as `provider/model`, for the picker in Settings.
pub fn list_models(program: &Path, home: &Path) -> Result<Vec<String>, String> {
    let workdir = WorkDir::new().map_err(|_| t!("provider.temp_folder").to_string())?;
    let run = Run {
        name: "Pi",
        program,
        verified: &[],
        args: vec!["--list-models".into()],
        envs: vec![("PI_OFFLINE", "1".into())],
        data_dirs: vec![home.join(".pi/agent/sessions")],
        stdin: String::new(),
    };
    Ok(parse_models(&cli::list(&run, &workdir)?))
}

/// Rows of `provider  model  context …` under a header row.
fn parse_models(table: &str) -> Vec<String> {
    let rows = table.lines().map(|line| line.split_whitespace().collect::<Vec<_>>());
    rows.filter(|cols| cols.len() >= 2 && cols[0] != "provider")
        .map(|cols| format!("{}/{}", cols[0], cols[1]))
        .collect()
}
