//! OpenCode adapter: `opencode run --standalone` with the session database in memory and a
//! private config whose only agent has every tool and permission denied.
//!
//! Spike S6 (OpenCode 2.3.0): `OPENCODE_DB=:memory:` keeps `opencode.db` unchanged, but every run
//! appends run metadata to `~/.local/share/opencode/log/opencode.log`, and `--log-level none`
//! does not stop it. With `XDG_DATA_HOME` in Retone's temp folder, 5 of 5 runs changed no files.

use super::cli::{self, FirstUse, Run, WorkDir};
use super::consent::Verdict;
use super::{Cancel, ErrorKind, Failure, Outcome};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Versions that passed `scripts/cli-history-check.sh`. Add one only after the check passes.
pub const VERIFIED: &[&str] = &["2.3.0"];

/// Goes up when the flags or environment below change, so a saved first-use verdict (ADR 0012)
/// does not cover a new command line.
pub const CHECK_REVISION: u32 = 1;

/// OpenCode 2.4.2 makes its run log (run metadata, no text, as in spike S6) and an empty `repos`
/// folder in the private data folder.
const CHECK_EXPECTED: &[&str] = &["data/opencode/log/**", "data/opencode/repos/"];

const CONFIG: &str = r#"{
  "$schema": "https://opencode.ai/config.json",
  "share": "disabled",
  "autoupdate": false,
  "snapshot": false,
  "default_agent": "retone",
  "agent": {
    "retone": {
      "mode": "primary",
      "description": "Rewrite text only",
      "prompt": "You rewrite text. Reply with the rewritten text only.",
      "tools": { "*": false },
      "permission": { "*": "deny" }
    }
  }
}"#;

/// Free models come from OpenCode's own provider and have their own limits and privacy terms.
pub fn is_free_model(model: &str) -> bool {
    model.starts_with("opencode/") && model.ends_with("-free")
}

/// `verified` is [`VERIFIED`] in the app; only `retone --cli-check` passes the installed version, to test it.
/// `verdicts` are the saved first-use checks of other versions; None refuses every other version.
/// The check watches the private config and data folder that every run already uses.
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
    if let Err(error) = cli::check_model("OpenCode", model) {
        return fail(Failure::new(ErrorKind::Setup, error));
    }
    let Ok(workdir) = WorkDir::new() else { return fail(Failure::new(ErrorKind::Other, t!("provider.temp_folder"))) };
    let Some(envs) = private_env(&workdir, home) else {
        return fail(Failure::new(ErrorKind::Other, t!("opencode.config_failed")));
    };
    let args: Vec<OsString> = ["run", "--standalone", "--model", model].iter().map(OsString::from).collect();
    let run = Run {
        name: "OpenCode",
        program,
        verified,
        args,
        envs,
        data_dirs: data_dirs(home),
        stdin: prompt,
        first_use: verdicts.map(|verdicts| FirstUse {
            verdicts,
            config: None,
            inputs: &["opencode.json", "data/opencode/auth.json"],
            expected: CHECK_EXPECTED,
            env: "OPENCODE_CONFIG_DIR",
        }),
        explain: None,
    };
    cli::execute(run, &workdir, text, cancel, home)
}

/// The model IDs `opencode models` prints with Retone's private config, so the picker in Settings
/// lists only models a rewrite can reach.
pub fn list_models(program: &Path, home: &Path) -> Result<Vec<String>, String> {
    let workdir = WorkDir::new().map_err(|_| t!("provider.temp_folder").to_string())?;
    let envs = private_env(&workdir, home).ok_or_else(|| t!("opencode.config_failed").to_string())?;
    let args = vec!["models".into()];
    let run = Run {
        name: "OpenCode",
        program,
        verified: &[],
        args,
        envs,
        data_dirs: data_dirs(home),
        stdin: String::new(),
        first_use: None,
        explain: None,
    };
    let output = cli::list(&run, &workdir)?;
    Ok(output
        .lines()
        .map(str::trim)
        .filter(|line| line.contains('/') && !line.contains(' '))
        .map(String::from)
        .collect())
}

/// Retone's config and an in-memory database, with the data folder in `workdir`.
fn private_env(workdir: &WorkDir, home: &Path) -> Option<Vec<(&'static str, OsString)>> {
    let config = workdir.path().join("opencode.json");
    let data = workdir.path().join("data");
    let text = config_with_keys(stored_api_keys(home))?;
    if std::fs::write(&config, text).is_err() || std::fs::create_dir_all(data.join("opencode")).is_err() {
        return None;
    }
    // Moving the data folder also hides OpenCode's login file; a copy in the temp folder keeps
    // connected providers working (OpenCode 2.3.0) and is deleted with the folder.
    let auth = home.join(".local/share/opencode/auth.json");
    if auth.is_file() {
        std::fs::copy(&auth, data.join("opencode/auth.json")).ok();
    }
    Some(vec![
        ("OPENCODE_DB", ":memory:".into()),
        ("XDG_DATA_HOME", data.into_os_string()),
        ("OPENCODE_CONFIG", config.into_os_string()),
        ("OPENCODE_CONFIG_DIR", workdir.path().as_os_str().to_owned()),
        ("OPENCODE_CONFIG_PROJECT_DISABLE", "1".into()),
        ("OPENCODE_DISABLE_PROJECT_CONFIG", "1".into()),
        ("OPENCODE_DISABLE_FILEWATCHER", "1".into()),
        ("OPENCODE_DISABLE_CLAUDE_CODE", "1".into()),
        ("OPENCODE_DISABLE_AUTOUPDATE", "1".into()),
    ])
}

/// OpenCode 2.5.1 keeps logins in the `credential` table of `opencode.db` and skips its `auth.json`
/// import for an in-memory database, so the private config carries the stored API keys. OAuth
/// logins have no such path. Newer and active rows come last, so they win.
fn stored_api_keys(home: &Path) -> Vec<(String, String)> {
    let db = home.join(".local/share/opencode/opencode.db");
    if !db.is_file() {
        return Vec::new();
    }
    let query = "SELECT integration_id AS id, json_extract(value, '$.key') AS key FROM credential \
                 WHERE json_extract(value, '$.type') = 'key' ORDER BY coalesce(active, 0), time_updated";
    // `immutable=1` takes no lock and leaves `opencode.db-shm` alone, which a plain read-only open
    // changes, so the file-write guard stays quiet. It skips the WAL: a login OpenCode has not
    // checkpointed yet shows up on a later rewrite.
    let output = std::process::Command::new("/usr/bin/sqlite3")
        .args(["-readonly", "-json"])
        .arg(format!("file:{}?immutable=1", db.display()))
        .arg(query)
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output();
    #[derive(serde::Deserialize)]
    struct Row {
        id: Option<String>,
        key: Option<String>,
    }
    // An empty result prints nothing, and an older database has no `credential` table.
    let rows: Vec<Row> = output.ok().and_then(|out| serde_json::from_slice(&out.stdout).ok()).unwrap_or_default();
    rows.into_iter().filter_map(|row| Some((row.id?, row.key?))).collect()
}

fn config_with_keys(keys: Vec<(String, String)>) -> Option<String> {
    if keys.is_empty() {
        return Some(CONFIG.to_string());
    }
    let mut config: serde_json::Value = serde_json::from_str(CONFIG).ok()?;
    let providers = config.as_object_mut()?.entry("provider").or_insert_with(|| serde_json::json!({}));
    for (id, key) in keys {
        providers[id] = serde_json::json!({ "options": { "apiKey": key } });
    }
    Some(config.to_string())
}

fn data_dirs(home: &Path) -> Vec<PathBuf> {
    [".local/share/opencode", ".local/state/opencode", ".cache/opencode", ".config/opencode"]
        .iter()
        .map(|dir| home.join(dir))
        .collect()
}
