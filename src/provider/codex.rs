//! Codex adapter: `codex exec --ephemeral` in a read-only sandbox, without the user's config or
//! rules, and with the shell, memories, plugins, apps and browser turned off.
//!
//! `--ignore-user-config` skips `config.toml` (its MCP servers and its `notify` program).
//! `memories` is on by default and could keep text on disk.
//!
//! Codex writes its state on every run, even with `--ephemeral`: `installation_id`, SQLite
//! databases (threads, logs, memories, goals, queue) and its bundled skills. So it runs with
//! `CODEX_HOME` in Retone's private temp folder, deleted after the run, with only a copy of the
//! user's `auth.json` for the login. The user's Codex home is never written.

use super::cli::{self, FirstUse, Run, WorkDir};
use super::consent::Verdict;
use super::{Cancel, ErrorKind, Failure, Outcome};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Versions that passed `scripts/cli-history-check.sh`. Add one only after the check passes.
pub const VERIFIED: &[&str] = &[];

/// Goes up when the flags or environment below change, so a saved first-use verdict (ADR 0012)
/// does not cover a new command line.
pub const CHECK_REVISION: u32 = 1;

/// What Codex 0.172.0 makes in a new home before it sends anything, and which holds no text. Its
/// SQLite databases are not here: their tables can hold prompts (threads, logs, memories), so
/// they fail the check.
const CHECK_EXPECTED: &[&str] = &["installation_id", "tmp/**", "skills/**"];

const DISABLED_FEATURES: [&str; 11] = [
    "shell_tool",
    "shell_snapshot",
    "memories",
    "apps",
    "plugins",
    "browser_use",
    "in_app_browser",
    "image_generation",
    "view_image",
    "tool_suggest",
    "skill_search",
];

/// `verified` is [`VERIFIED`] in the app; only `retone --cli-check` passes the installed version, to test it.
/// `verdicts` are the saved first-use checks of other versions; None refuses every other version.
/// The check watches the private Codex home that every run already uses.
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
    if let Err(error) = cli::check_model("Codex", model) {
        return fail(Failure::new(ErrorKind::Setup, error));
    }
    let Ok(workdir) = WorkDir::new() else { return fail(Failure::new(ErrorKind::Other, t!("provider.temp_folder"))) };
    let user_home = user_home(home);
    let Some(envs) = private_env(&workdir, &user_home) else {
        return fail(Failure::new(ErrorKind::Other, t!("provider.temp_folder")));
    };
    let mut args: Vec<OsString> = [
        "exec",
        "--ephemeral",
        "--skip-git-repo-check",
        "--ignore-user-config",
        "--ignore-rules",
        "--sandbox",
        "read-only",
        "--color",
        "never",
    ]
    .iter()
    .map(OsString::from)
    .collect();
    for feature in DISABLED_FEATURES {
        args.extend(["--disable".into(), feature.into()]);
    }
    // `-` reads the prompt from stdin; it must come last.
    args.extend(["--model".into(), model.into(), "-".into()]);
    let run = Run {
        name: "Codex",
        program,
        verified,
        args,
        envs,
        data_dirs: data_dirs(&user_home),
        stdin: prompt,
        first_use: verdicts.map(|verdicts| FirstUse {
            verdicts,
            config: None,
            inputs: &["auth.json"],
            expected: CHECK_EXPECTED,
            env: "CODEX_HOME",
        }),
        explain: None,
    };
    cli::execute(run, &workdir, text, cancel, home)
}

/// The model slugs that Codex lists in its own picker (`codex debug models`, visibility "list"),
/// read with the private Codex home, so the catalog cache it refreshes is deleted afterwards.
pub fn list_models(program: &Path, home: &Path) -> Result<Vec<String>, String> {
    let workdir = WorkDir::new().map_err(|_| t!("provider.temp_folder").to_string())?;
    let user_home = user_home(home);
    let envs = private_env(&workdir, &user_home).ok_or_else(|| t!("provider.temp_folder").to_string())?;
    let args = vec!["debug".into(), "models".into()];
    let run = Run {
        name: "Codex",
        program,
        verified: &[],
        args,
        envs,
        data_dirs: data_dirs(&user_home),
        stdin: String::new(),
        first_use: None,
        explain: None,
    };
    let output = cli::list(&run, &workdir)?;
    parse_models(&output).ok_or_else(|| t!("cli.list_failed", name = "Codex", error = t!("cli.list_unreadable")))
}

/// None when the output is not a catalog (another schema, or cut off at the output limit), so
/// Settings says the list failed, not that Codex has no models.
fn parse_models(json: &str) -> Option<Vec<String>> {
    let catalog: serde_json::Value = serde_json::from_str(json).ok()?;
    let models = catalog.get("models")?.as_array()?;
    let listed = models.iter().filter(|m| m["visibility"] == "list");
    Some(listed.filter_map(|m| m["slug"].as_str().map(String::from)).collect())
}

/// The user's Codex home: the same rule as the release gate's ${CODEX_HOME:-$HOME/.codex}.
fn user_home(home: &Path) -> PathBuf {
    rune_core::env::var("CODEX_HOME")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".codex"))
}

/// A private Codex home in `workdir` with only a copy of the login. CODEX_SQLITE_HOME would move
/// the databases out again, so it points there too.
fn private_env(workdir: &WorkDir, user_home: &Path) -> Option<Vec<(&'static str, OsString)>> {
    let private = workdir.path().join("codex");
    std::fs::create_dir(&private).ok()?;
    let auth = user_home.join("auth.json");
    if auth.is_file() {
        std::fs::copy(&auth, private.join("auth.json")).ok();
    }
    Some(vec![("CODEX_HOME", private.clone().into_os_string()), ("CODEX_SQLITE_HOME", private.into_os_string())])
}

/// Nothing should change in the user's Codex home; the guard watches its top level and every
/// sessions/YYYY/MM/DD folder. The release gate checks all of it, and is the proof.
fn data_dirs(user_home: &Path) -> Vec<PathBuf> {
    [user_home.to_path_buf(), user_home.join("sessions"), user_home.join("memories")]
        .into_iter()
        .chain(session_folders(&user_home.join("sessions")))
        .collect()
}

/// Every `YYYY`, `YYYY/MM` and `YYYY/MM/DD` folder under `sessions`. The guard reads one level below
/// each folder, so a new file in an existing day folder shows only if that folder is watched.
fn session_folders(sessions: &Path) -> Vec<PathBuf> {
    let subfolders = |dir: &Path| -> Vec<PathBuf> {
        std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect()
    };
    let mut level = vec![sessions.to_path_buf()];
    let mut all = Vec::new();
    for _ in 0..3 {
        level = level.iter().flat_map(|dir| subfolders(dir)).collect();
        all.extend(level.iter().cloned());
    }
    all
}
