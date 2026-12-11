//! Pi adapter: `pi -p --no-session` with every tool, extension and context file turned off.
//! Spike S6: Pi 1.5.2 wrote nothing under `~/.pi/agent` in 5 of 5 runs.

use super::cli::{self, FirstUse, Run, WorkDir};
use super::consent::Verdict;
use super::{Cancel, ErrorKind, Failure, Outcome};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::Path;

/// Versions that passed `scripts/cli-history-check.sh`. Add one only after the check passes.
pub const VERIFIED: &[&str] = &["1.5.2", "1.6.0", "1.6.1", "1.7.0", "1.9.1"];

/// Goes up when the flags or environment below change, so a saved first-use verdict (ADR 0012)
/// does not cover a new command line.
pub const CHECK_REVISION: u32 = 1;

/// What Pi needs to reach the model; Pi makes `models-store.json` when it is missing.
const CHECK_INPUTS: &[&str] = &["auth.json", "models.json", "models-store.json", "settings.json"];

/// `verified` is [`VERIFIED`] in the app; only `retone --cli-check` passes the installed version, to test it.
/// `verdicts` are the saved first-use checks of other versions; None refuses every other version.
/// `prompt` goes on stdin; `text` is the selection, for the answer cap and redaction.
#[allow(clippy::too_many_arguments)]
pub fn rewrite(
    verified: &[&str],
    verdicts: Option<&BTreeMap<String, Verdict>>,
    program: &Path,
    model: &str,
    prompt: String,
    text: &str,
    cancel: &Cancel,
    home: &Path,
) -> Outcome {
    let fail = |error: Failure| Outcome::answer(Err(error));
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
        first_use: verdicts.map(|verdicts| FirstUse {
            verdicts,
            config: Some(config_dir(rune_core::env::var("PI_CODING_AGENT_DIR"), home)),
            inputs: CHECK_INPUTS,
            expected: &[],
            env: "PI_CODING_AGENT_DIR",
        }),
        explain: Some(explain),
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
        first_use: None,
        explain: None,
    };
    Ok(parse_models(&cli::list(&run, &workdir)?))
}

/// Pi's two model errors. Without a login it prints "No API key found for opencode-go." and then
/// paths to its docs; a model it does not know gives `Model "x/y" not found.`
fn explain(version: &str, _checking: bool, output: &str) -> Option<String> {
    output.lines().map(str::trim).find_map(|line| {
        if let Some(provider) = line.strip_prefix("No API key found for ") {
            let provider = provider.trim_end_matches('.').trim_matches('"');
            return Some(t!("pi.no_login", version = version, provider = provider));
        }
        let model = line.trim_start_matches("Error:").trim().strip_prefix("Model \"")?;
        let (model, rest) = model.split_once('"')?;
        rest.trim_start().starts_with("not found").then(|| t!("pi.unknown_model", version = version, model = model))
    })
}

/// Rows of `provider  model  context …` under a header row.
fn parse_models(table: &str) -> Vec<String> {
    let rows = table.lines().map(|line| line.split_whitespace().collect::<Vec<_>>());
    rows.filter(|cols| cols.len() >= 2 && cols[0] != "provider")
        .map(|cols| format!("{}/{}", cols[0], cols[1]))
        .collect()
}

/// The config folder a normal run reads: `PI_CODING_AGENT_DIR` (from `var`) when it is an absolute
/// path, else `~/.pi/agent`. The first-use check links its inputs from here.
fn config_dir(var: Option<String>, home: &Path) -> std::path::PathBuf {
    var.filter(|dir| dir.starts_with('/')).map_or_else(|| home.join(".pi/agent"), Into::into)
}
