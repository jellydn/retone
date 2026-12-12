use super::*;
use crate::provider::consent::Verdict;
use crate::provider::{Cancel, ErrorKind, claude, codex, opencode, pi};
use crate::styles::{Style, build_single};
use std::os::unix::fs::PermissionsExt;
use std::sync::OnceLock;

/// A fake home and a stub CLI that records what it got into `<home>/record/`, then runs `body`.
struct Stub {
    _dir: WorkDir,
    home: PathBuf,
    program: PathBuf,
}

impl Stub {
    fn new(version: &str, body: &str) -> Stub {
        let dir = WorkDir::new().expect("dir");
        let home = dir.path().join("home");
        std::fs::create_dir_all(home.join("record")).expect("record");
        for data in [".pi/agent/sessions", ".local/share/opencode/log", ".local/state/opencode", ".config/opencode"] {
            std::fs::create_dir_all(home.join(data)).expect("data");
        }
        let program = dir.path().join("cli");
        let record = home.join("record");
        let script = format!(
            "if [ \"$1\" = --version ]; then echo 'tool v{version}'; exit 0; fi\n\
             printf '%s\\n' \"$@\" > '{r}/argv'\npwd > '{r}/cwd'\nenv > '{r}/env'\ncat > '{r}/stdin'\n{body}\n",
            r = record.display()
        );
        std::fs::write(dir.path().join("body.sh"), script).expect("write");
        std::os::unix::fs::symlink(shared_program(), &program).expect("link");
        Stub { _dir: dir, home, program }
    }

    fn record(&self, name: &str) -> String {
        std::fs::read_to_string(self.home.join("record").join(name)).unwrap_or_default()
    }
}

/// The one executable behind every stub: it runs the `body.sh` next to the link it was started
/// from. macOS Gatekeeper scans each new executable on its first run, with a network lookup that
/// can take seconds; one new script per test sometimes passed the 5 s version deadline. This
/// file keeps its content across runs, and its first run here takes the scan before any test's
/// deadline starts.
fn shared_program() -> &'static Path {
    static PROGRAM: OnceLock<PathBuf> = OnceLock::new();
    PROGRAM.get_or_init(|| {
        let program = std::env::temp_dir().join("retone-test-stub");
        let script = "#!/bin/sh\n. \"$(dirname \"$0\")/body.sh\"\n";
        if std::fs::read_to_string(&program).ok().as_deref() != Some(script) {
            // Write and rename, so another test process never runs a half-written file.
            let staged = std::env::temp_dir().join(format!("retone-test-stub-{}", std::process::id()));
            std::fs::write(&staged, script).expect("write");
            std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755)).expect("chmod");
            std::fs::rename(&staged, &program).expect("rename");
        }
        let warm = WorkDir::new().expect("dir");
        std::fs::write(warm.path().join("body.sh"), "").expect("write");
        std::os::unix::fs::symlink(&program, warm.path().join("cli")).expect("link");
        std::process::Command::new(warm.path().join("cli")).status().expect("warm-up run");
        program
    })
}

const SECRET: &str = "the meeting are moved to tuesday";

fn prompt() -> String {
    build_single(&Style::Clear, SECRET, None)
}

#[test]
fn pi_runs_without_session_or_tools_and_gets_the_text_only_on_stdin() {
    let stub = Stub::new("1.5.2", "echo 'The meeting moved to Tuesday.'");
    let out =
        pi::rewrite(pi::VERIFIED, None, &stub.program, "ollama/qwen", prompt(), SECRET, &Cancel::default(), &stub.home);
    assert_eq!(out, Outcome { answer: Ok("The meeting moved to Tuesday.".into()), wrote_files: None, checked: None });
    let argv = stub.record("argv");
    for flag in ["-p", "--no-session", "--no-tools", "--no-extensions", "--no-skills", "--no-context-files"] {
        assert!(argv.lines().any(|line| line == flag), "{flag} missing: {argv}");
    }
    assert!(argv.ends_with("--model\nollama/qwen\n"), "{argv}");
    assert!(!argv.contains(SECRET), "the text must not be in argv");
    assert!(stub.record("stdin").contains(&format!("<text>\n{SECRET}\n</text>")));
    let cwd = PathBuf::from(stub.record("cwd").trim());
    assert!(cwd.file_name().is_some_and(|n| n.to_string_lossy().starts_with("retone-")), "{cwd:?}");
    assert!(!cwd.exists(), "the temp folder is removed after the run");
    assert!(stub.record("env").contains("NO_COLOR=1"));
}

#[test]
fn a_cli_retry_shows_the_earlier_answer_in_the_prompt() {
    let stub = Stub::new("1.5.2", "echo 'Tuesday now.'");
    let env = crate::provider::Env {
        home: stub.home.clone(),
        pi_program: stub.program.clone(),
        opencode_program: "opencode".into(),
        claude_program: "claude".into(),
        codex_program: "codex".into(),
        local_api_key: None,
        verdicts: Default::default(),
    };
    let provider = crate::provider::Provider::Pi { model: "m".into() };
    let retry = crate::provider::Retry { previous: Some("The meeting moved to Tuesday.".into()) };
    let out = provider.rewrite(&Style::Clear, SECRET, Some(&retry), &Cancel::default(), &env, &|_| {});
    assert_eq!(out.answer, Ok("Tuesday now.".into()));
    assert!(stub.record("stdin").contains("<earlier>\nThe meeting moved to Tuesday.\n</earlier>"));
}

#[test]
fn opencode_keeps_its_data_in_memory_and_in_the_temp_folder() {
    let stub = Stub::new("2.3.0", "echo 'Done.'");
    let out = opencode::rewrite(
        opencode::VERIFIED,
        None,
        &stub.program,
        "opencode/beam-free",
        prompt(),
        SECRET,
        &Cancel::default(),
        &stub.home,
    );
    assert_eq!(out.answer, Ok("Done.".into()));
    let env = stub.record("env");
    // `pwd` resolves macOS's /var → /private/var link, so compare by the temp folder's name.
    let cwd = stub.record("cwd");
    let folder = Path::new(cwd.trim()).file_name().expect("name").to_string_lossy().into_owned();
    let var = |key: &str| env.lines().find_map(|line| line.strip_prefix(&format!("{key}="))).unwrap_or_default();
    assert!(env.contains("OPENCODE_DB=:memory:"));
    assert!(var("XDG_DATA_HOME").ends_with(&format!("{folder}/data")), "{}", var("XDG_DATA_HOME"));
    assert!(var("OPENCODE_CONFIG").ends_with(&format!("{folder}/opencode.json")));
    assert!(env.contains("OPENCODE_CONFIG_PROJECT_DISABLE=1"));
    assert_eq!(stub.record("argv"), "run\n--standalone\n--model\nopencode/beam-free\n");
}

#[test]
fn opencode_gets_stored_api_keys_through_its_private_config() {
    let stub = Stub::new("2.3.0", "cat \"$OPENCODE_CONFIG\" > \"$(dirname \"$0\")/home/record/config\"; echo 'Done.'");
    let db = stub.home.join(".local/share/opencode/opencode.db");
    let sql =
        "CREATE TABLE credential (id text, integration_id text, value text, active integer, time_updated integer);
        INSERT INTO credential VALUES ('1', 'anthropic', '{\"type\":\"key\",\"key\":\"sk-old\"}', NULL, 1);
        INSERT INTO credential VALUES ('2', 'anthropic', '{\"type\":\"key\",\"key\":\"sk-new\"}', 1, 0);
        INSERT INTO credential VALUES ('3', 'github-copilot', '{\"type\":\"oauth\",\"access\":\"a\"}', 1, 2);";
    let made = std::process::Command::new("/usr/bin/sqlite3").arg(&db).arg(sql).status().expect("sqlite3");
    assert!(made.success());
    let out = opencode::rewrite(
        opencode::VERIFIED,
        None,
        &stub.program,
        "anthropic/claude",
        prompt(),
        SECRET,
        &Cancel::default(),
        &stub.home,
    );
    assert_eq!(out.answer, Ok("Done.".into()));
    let config: serde_json::Value = serde_json::from_str(&stub.record("config")).expect("config is JSON");
    assert_eq!(config["provider"]["anthropic"]["options"]["apiKey"], "sk-new", "the active login wins");
    assert!(config["provider"].get("github-copilot").is_none(), "OAuth logins cannot go in the config");
    assert_eq!(config["default_agent"], "retone");
}

#[test]
fn claude_code_runs_without_sessions_tools_or_hooks() {
    let stub = Stub::new("2.1.66", "echo 'Done.'");
    let out = claude::rewrite(
        &["2.1.66"],
        None,
        &stub.program,
        "claude-haiku-5-5",
        prompt(),
        SECRET,
        &Cancel::default(),
        &stub.home,
    );
    assert_eq!(out.answer, Ok("Done.".into()));
    let argv: Vec<String> = stub.record("argv").lines().map(String::from).collect();
    let after = |flag: &str| argv.iter().position(|a| a == flag).and_then(|i| argv.get(i + 1)).cloned();
    assert!(argv.contains(&"--no-session-persistence".into()) && argv.contains(&"--strict-mcp-config".into()));
    // An empty --tools list turns every tool off; a missing value would keep them all.
    assert_eq!(after("--tools").as_deref(), Some(""));
    assert_eq!(after("--setting-sources").as_deref(), Some("user"), "no project or local settings");
    assert_eq!(after("--settings").as_deref(), Some(r#"{"disableAllHooks":true}"#));
    assert_eq!(argv.last().map(String::as_str), Some("claude-haiku-5-5"));
    assert!(stub.record("env").contains("CLAUDE_CODE_SKIP_PROMPT_HISTORY=1"));
    assert!(!stub.record("argv").contains(SECRET) && stub.record("stdin").contains(SECRET));
}

#[test]
fn codex_runs_ephemeral_read_only_with_memories_off_and_the_prompt_on_stdin() {
    let stub = Stub::new("0.171.0", "echo 'Done.'");
    let out = codex::rewrite(
        &["0.171.0"],
        None,
        &stub.program,
        "gpt-6-luna",
        prompt(),
        SECRET,
        &Cancel::default(),
        &stub.home,
    );
    assert_eq!(out.answer, Ok("Done.".into()));
    let argv = stub.record("argv");
    for flag in [
        "exec\n",
        "--ephemeral\n",
        "--ignore-user-config\n",
        "--sandbox\nread-only\n",
        "--disable\nmemories\n",
        "--disable\nshell_tool\n",
    ] {
        assert!(argv.contains(flag), "{flag:?} missing: {argv}");
    }
    // `-` (read stdin) must be the last argument, after the model.
    assert!(argv.ends_with("--model\ngpt-6-luna\n-\n"), "{argv}");
    assert!(!argv.contains(SECRET) && stub.record("stdin").contains(SECRET));
}

#[test]
fn codex_runs_with_a_private_home_that_has_only_the_login() {
    let stub = Stub::new("0.171.0", "echo state > \"$CODEX_HOME/state_5.sqlite\"; ls \"$CODEX_HOME\"");
    let user_home = stub.home.join(".codex");
    std::fs::create_dir_all(&user_home).expect("codex home");
    std::fs::write(user_home.join("auth.json"), "{}").expect("auth");
    std::fs::write(user_home.join("config.toml"), "model = \"x\"").expect("config");
    let out = codex::rewrite(&["0.171.0"], None, &stub.program, "m", prompt(), SECRET, &Cancel::default(), &stub.home);
    // The child saw only the login copy (and wrote its state) in the private home.
    assert_eq!(out.answer, Ok("auth.json\nstate_5.sqlite".into()));
    assert_eq!(out.wrote_files, None, "the user's Codex home is unchanged");
    let env = stub.record("env");
    let private = env.lines().find_map(|l| l.strip_prefix("CODEX_HOME=")).expect("CODEX_HOME").to_string();
    assert!(env.contains(&format!("CODEX_SQLITE_HOME={private}")), "{env}");
    assert!(!std::path::Path::new(&private).exists(), "the private home is deleted after the run");
    assert!(!user_home.join("state_5.sqlite").exists());
}

#[test]
fn an_adapter_with_no_verified_version_refuses_every_version() {
    let stub = Stub::new("2.1.66", "echo never");
    let out = claude::rewrite(&[], None, &stub.program, "m", prompt(), SECRET, &Cancel::default(), &stub.home);
    assert_eq!(
        out.answer.map_err(|f| f.message),
        Err("Claude Code 2.1.66 is not verified for no-history use. No Claude Code version is verified yet. \
             Choose another provider or keep a verified version."
            .into())
    );
    assert_eq!(stub.record("stdin"), "", "the stub never got the text");
}

#[test]
fn an_unverified_version_is_refused_before_any_request() {
    let stub = Stub::new("2.4.0", "echo never");
    let out = opencode::rewrite(
        opencode::VERIFIED,
        None,
        &stub.program,
        "opencode/x",
        prompt(),
        SECRET,
        &Cancel::default(),
        &stub.home,
    );
    assert_eq!(out.answer.as_ref().map_err(|f| f.kind), Err(ErrorKind::Setup), "fixed in Settings");
    assert_eq!(
        out.answer.map_err(|f| f.message),
        Err("OpenCode 2.4.0 is not verified for no-history use. Retone supports OpenCode 2.3.0. \
             Choose another provider or keep a verified version."
            .into())
    );
    assert_eq!(stub.record("stdin"), "", "the stub never got the text");
}

#[test]
fn a_cli_that_writes_into_its_data_folder_is_reported_and_nothing_is_deleted() {
    // The fake home sits next to the stub link. A wrapper that set HOME would be one more new
    // executable for Gatekeeper to scan (see `shared_program`).
    let stub = Stub::new("1.5.2", "echo session > \"$(dirname \"$0\")/home/.pi/agent/sessions/new.jsonl\"; echo ok");
    let out = pi::rewrite(pi::VERIFIED, None, &stub.program, "m", prompt(), SECRET, &Cancel::default(), &stub.home);
    assert_eq!(out.answer, Ok("ok".into()), "the result still shows");
    assert_eq!(out.wrote_files, Some(stub.home.join(".pi/agent/sessions")));
    assert!(stub.home.join(".pi/agent/sessions/new.jsonl").exists(), "Retone never deletes CLI files");
}

#[test]
fn a_codex_session_in_an_existing_day_folder_is_reported() {
    let dir = WorkDir::new().expect("dir");
    let day = dir.path().join("home/.codex/sessions/2026/11/22");
    std::fs::create_dir_all(&day).expect("day");
    // A later month folder too, so a guard that watches only the newest one misses the change.
    std::fs::create_dir_all(dir.path().join("home/.codex/sessions/2026/12/01")).expect("later");
    let stub = Stub::new("0.171.0", &format!("echo s > '{}/rollout.jsonl'; echo ok", day.display()));
    let home = dir.path().join("home");
    let out = codex::rewrite(&["0.171.0"], None, &stub.program, "m", prompt(), SECRET, &Cancel::default(), &home);
    assert_eq!(out.answer, Ok("ok".into()));
    // Reported as the data folder that holds the change.
    assert_eq!(out.wrote_files, Some(home.join(".codex")));
}

#[test]
fn cancel_kills_the_child_and_errors_are_redacted() {
    let stub = Stub::new("1.5.2", "sleep 30");
    let cancel = Cancel::default();
    let flag = cancel.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        flag.cancel();
    });
    let started = rune_core::time::now();
    let out = pi::rewrite(pi::VERIFIED, None, &stub.program, "m", prompt(), SECRET, &cancel, &stub.home);
    assert_eq!(out.answer.map_err(|f| f.message), Err("Cancelled.".into()));
    assert!(started.elapsed() < Duration::from_secs(5));

    let failing = Stub::new("1.5.2", &format!("echo 'Error: bad input {SECRET}' >&2; exit 1"));
    let out =
        pi::rewrite(pi::VERIFIED, None, &failing.program, "m", prompt(), SECRET, &Cancel::default(), &failing.home);
    assert_eq!(out.answer.map_err(|f| f.message), Err("Pi failed: bad input [selected text]".into()));
}

#[test]
fn model_ids_that_look_like_flags_are_refused() {
    let stub = Stub::new("1.5.2", "echo never");
    for model in ["", "--tools", "a b", "x\ny"] {
        let out =
            pi::rewrite(pi::VERIFIED, None, &stub.program, model, prompt(), SECRET, &Cancel::default(), &stub.home);
        assert!(out.answer.is_err(), "{model:?}");
    }
    assert_eq!(stub.record("stdin"), "");
}

#[test]
fn versions_and_escape_codes_are_parsed() {
    assert_eq!(parse_version("opencode v2.3.0\n").as_deref(), Some("2.3.0"));
    assert_eq!(parse_version("1.5.2").as_deref(), Some("1.5.2"));
    assert_eq!(parse_version("version 2.3"), None);
    assert_eq!(strip_ansi("\u{1b}[91m\u{1b}[1mError: \u{1b}[0mlimit"), "Error: limit");
}

#[test]
fn a_cli_that_fails_its_version_check_says_what_it_printed_not_that_it_is_missing() {
    let stub = Stub::new("1.5.2", "echo never");
    let body = stub.program.parent().expect("dir").join("body.sh");
    std::fs::write(
        body,
        "echo 'Warning: a plugin noticed something' >&2\necho 'env: node: No such file or directory' >&2\nexit 127\n",
    )
    .expect("write");
    let out = pi::rewrite(pi::VERIFIED, None, &stub.program, "m/x", prompt(), SECRET, &Cancel::default(), &stub.home);
    assert_eq!(
        out.answer.map_err(|f| f.message),
        Err("Pi was found but did not start: env: node: No such file or directory".into())
    );
}

#[test]
fn pi_model_lists_skip_the_header_and_join_provider_and_model() {
    let stub = Stub::new(
        "1.7.0",
        "printf 'provider  model  context\\nollama  qwen2.5:7b  32K\\nanthropic  claude-haiku-5-5  200K\\n\\n'",
    );
    let models = pi::list_models(&stub.program, &stub.home).expect("list");
    assert_eq!(models, ["ollama/qwen2.5:7b", "anthropic/claude-haiku-5-5"]);
    assert_eq!(stub.record("argv"), "--list-models\n");
}

#[test]
fn codex_model_lists_keep_only_models_its_own_picker_shows() {
    let json = r#"{"models":[{"slug":"gpt-6-luna","visibility":"list"},{"slug":"codex-auto-review","visibility":"hide"},{"slug":"gpt-6-sol","visibility":"list"}]}"#;
    let stub = Stub::new("0.171.0", &format!("printf '%s' '{json}'"));
    let models = codex::list_models(&stub.program, &stub.home).expect("list");
    assert_eq!(models, ["gpt-6-luna", "gpt-6-sol"]);
    let env = stub.record("env");
    let private = env.lines().find_map(|l| l.strip_prefix("CODEX_HOME=")).expect("CODEX_HOME");
    assert!(!Path::new(private).exists(), "the catalog cache goes with the private home");
}

#[test]
fn codex_output_that_is_not_a_catalog_is_an_error_not_an_empty_list() {
    let stub = Stub::new("0.171.0", "printf '%s' '{\"data\":[]}'");
    let error = codex::list_models(&stub.program, &stub.home).expect_err("not a catalog");
    assert!(error.contains("not a model list"), "{error}");
    let empty = Stub::new("0.171.0", "printf '%s' '{\"models\":[]}'");
    assert_eq!(codex::list_models(&empty.program, &empty.home), Ok(vec![]), "a real empty catalog stays empty");
}

fn pi_first_use(stub: &Stub, verdict: Option<Verdict>) -> Outcome {
    let verdicts: BTreeMap<String, Verdict> = verdict.into_iter().map(|v| ("9.9.0".to_string(), v)).collect();
    pi::rewrite(pi::VERIFIED, Some(&verdicts), &stub.program, "m", prompt(), SECRET, &Cancel::default(), &stub.home)
}

#[test]
fn a_new_pi_version_asks_for_the_check_before_any_request() {
    let stub = Stub::new("9.9.0", "echo never");
    let out = pi_first_use(&stub, None);
    let failure = out.answer.expect_err("not run");
    assert_eq!((failure.kind, failure.version.as_deref()), (ErrorKind::NewVersion, Some("9.9.0")));
    assert_eq!(stub.record("stdin"), "", "the stub never got the text");
    assert_eq!(out.checked, None);
}

#[test]
fn the_first_use_check_runs_in_a_private_config_copy_and_passes_when_nothing_is_saved() {
    let stub = Stub::new("9.9.0", "echo 'Tuesday.'");
    std::fs::write(stub.home.join(".pi/agent/auth.json"), "{}").expect("auth");
    let out = pi_first_use(&stub, Some(Verdict::Allowed));
    assert_eq!(out.answer, Ok("Tuesday.".into()));
    assert_eq!(out.checked, Some(("9.9.0".into(), Verdict::Passed)));
    let env = stub.record("env");
    let private = env.lines().find_map(|l| l.strip_prefix("PI_CODING_AGENT_DIR=")).expect("private config");
    assert!(!private.starts_with(&*stub.home.to_string_lossy()), "not the real folder: {private}");
    assert!(!Path::new(private).exists(), "deleted after the run");
    let home = rune_core::env::var("HOME").expect("HOME");
    assert!(env.lines().any(|l| l == format!("HOME={home}")), "HOME stays real, so the guard sees real writes");
}

#[test]
fn a_new_version_that_saves_a_session_fails_the_check_and_its_answer_is_dropped() {
    // A refreshed auth.json is not history (and must reach the real file); a sessions folder is.
    let body = "echo t > \"$PI_CODING_AGENT_DIR/auth.json\"; mkdir \"$PI_CODING_AGENT_DIR/sessions\"; \
                echo s > \"$PI_CODING_AGENT_DIR/sessions/x.jsonl\"; echo 'Tuesday.'";
    let stub = Stub::new("9.9.0", body);
    std::fs::write(stub.home.join(".pi/agent/auth.json"), "{}").expect("auth");
    let out = pi_first_use(&stub, Some(Verdict::Allowed));
    assert_eq!(out.checked, Some(("9.9.0".into(), Verdict::Failed("sessions".into()))));
    let failure = out.answer.expect_err("dropped");
    assert_eq!((failure.kind, failure.version.as_deref()), (ErrorKind::CheckFailed, Some("9.9.0")));
    assert!(
        failure.message.starts_with("Pi 9.9.0 saved files during Retone's check (sessions)"),
        "{}",
        failure.message
    );
    let auth = std::fs::read_to_string(stub.home.join(".pi/agent/auth.json")).ok();
    assert_eq!(auth.as_deref(), Some("t\n"), "a refreshed login reaches the real file, as in a normal run");

    let again = Stub::new("9.9.0", "echo never");
    let out = pi_first_use(&again, Some(Verdict::Failed("sessions".into())));
    assert_eq!(out.answer.map_err(|f| f.kind), Err(ErrorKind::CheckFailed), "a failed version stays refused");
    assert_eq!(again.record("stdin"), "");
}

#[test]
fn an_accepted_version_runs_on_the_real_config_and_its_writes_do_not_turn_it_off() {
    let body = "echo s > \"$(dirname \"$0\")/home/.pi/agent/sessions/new.jsonl\"; echo 'Tuesday.'";
    let stub = Stub::new("9.9.0", body);
    let out = pi_first_use(&stub, Some(Verdict::Accepted("sessions".into())));
    assert_eq!(out, Outcome { answer: Ok("Tuesday.".into()), wrote_files: None, checked: None });
    assert!(!stub.record("env").contains("PI_CODING_AGENT_DIR="), "no check: the real config folder");
    assert!(stub.home.join(".pi/agent/sessions/new.jsonl").exists(), "the user accepted that it keeps this");

    // The same write from a version that was never accepted still turns the adapter off.
    let verified = Stub::new("1.5.2", body);
    let out = pi_first_use(&verified, None);
    assert_eq!(out.wrote_files, Some(verified.home.join(".pi/agent/sessions")));
}

#[test]
fn a_private_folder_that_cannot_be_read_after_the_check_saves_no_verdict() {
    let body = "mkdir \"$PI_CODING_AGENT_DIR/sessions\"; echo s > \"$PI_CODING_AGENT_DIR/sessions/x.jsonl\"; \
                chmod 000 \"$PI_CODING_AGENT_DIR\"; echo 'Tuesday.'";
    let stub = Stub::new("9.9.0", body);
    let out = pi_first_use(&stub, Some(Verdict::Allowed));
    assert_eq!(out.checked, None, "nothing proved, so the next rewrite checks again");
    let env = stub.record("env");
    let private = env.lines().find_map(|l| l.strip_prefix("PI_CODING_AGENT_DIR=")).expect("private config");
    assert!(!Path::new(private).exists(), "the hidden folder is still deleted");
}

#[test]
fn pi_model_errors_name_the_cause_and_never_show_a_docs_path() {
    // Pi 1.6.0's exact output for a model whose provider has no login.
    let no_login = "echo 'Warning: No models match pattern \"openai-codex/gpt-6-luna\"' >&2; \
                    printf 'No API key found for opencode-go.\\n\\nUse /login to log into a provider via OAuth or API key. See:\\n  %s/x/docs/providers.md\\n  %s/x/docs/models.md\\n' \"$HOME\" \"$HOME\" >&2; exit 1";
    let unknown =
        "echo 'Error: Model \"nosuch/zzz\" not found. Use --list-models to see available models.' >&2; exit 1";
    for (body, model, expected) in [
        (no_login, "opencode-go/hy4-flash-free", "Pi 1.5.2 has no login for opencode-go."),
        (unknown, "nosuch/zzz", "Model nosuch/zzz is not known to Pi 1.5.2."),
    ] {
        let stub = Stub::new("1.5.2", body);
        let out =
            pi::rewrite(pi::VERIFIED, None, &stub.program, model, prompt(), SECRET, &Cancel::default(), &stub.home);
        let failure = out.answer.expect_err("failed");
        assert_eq!(failure.kind, ErrorKind::Setup, "{}", failure.message);
        assert!(failure.message.starts_with(expected), "{}", failure.message);
        assert!(!failure.message.contains(".md"), "no docs path: {}", failure.message);
    }
}

#[test]
fn an_unknown_failure_never_ends_on_a_path_line() {
    // A home folder with a space, and a path that is part of the message, which stays.
    for (tail, expected) in [
        ("  /Users/Jane Doe/x/docs/models.md", "Pi failed: Connection refused."),
        ("/opt/x/models.json: permission denied", "Pi failed: /opt/x/models.json: permission denied"),
    ] {
        let body = format!("printf 'Connection refused.\\n%s\\n' '{tail}' >&2; exit 1");
        let stub = Stub::new("1.5.2", &body);
        let out = pi::rewrite(pi::VERIFIED, None, &stub.program, "m", prompt(), SECRET, &Cancel::default(), &stub.home);
        assert_eq!(out.answer.map_err(|f| f.message), Err(expected.into()));
    }
}

fn claude_first_use(stub: &Stub, verdict: Verdict) -> Outcome {
    let verdicts = BTreeMap::from([("9.9.0".to_string(), verdict)]);
    claude::rewrite(&[], Some(&verdicts), &stub.program, "m", prompt(), SECRET, &Cancel::default(), &stub.home)
}

#[test]
fn claude_start_up_state_passes_the_check_but_a_session_file_fails_it() {
    // What 2.1.332 makes in a new config folder; `sessions` may exist only empty.
    let start_up = "d=\"$CLAUDE_CONFIG_DIR\"; echo '{}' > \"$d/.claude.json\"; date > \"$d/.last-cleanup\"; mkdir -p \"$d/backups\" \"$d/plugins/store\" \"$d/sessions\"; \
                    echo b > \"$d/backups/.claude.json.backup.1\"; echo p > \"$d/plugins/store/builtin.json\"";
    let stub = Stub::new("9.9.0", &format!("{start_up}; echo 'Tuesday.'"));
    std::fs::create_dir_all(stub.home.join(".claude")).expect("config");
    std::fs::write(stub.home.join(".claude/settings.json"), "{}").expect("settings");
    let out = claude_first_use(&stub, Verdict::Allowed);
    assert_eq!((out.answer, out.checked), (Ok("Tuesday.".into()), Some(("9.9.0".into(), Verdict::Passed))));
    let env = stub.record("env");
    let private = env.lines().find_map(|l| l.strip_prefix("CLAUDE_CONFIG_DIR=")).expect("private config");
    assert!(!private.starts_with(&*stub.home.to_string_lossy()), "not the real folder: {private}");
    assert!(env.contains("CLAUDE_CODE_DISABLE_AUTO_MEMORY=1"));

    let saves =
        Stub::new("9.9.0", &format!("{start_up}; echo s > \"$CLAUDE_CONFIG_DIR/sessions/x.jsonl\"; echo 'Tuesday.'"));
    let out = claude_first_use(&saves, Verdict::Allowed);
    assert_eq!(out.checked, Some(("9.9.0".into(), Verdict::Failed("sessions".into()))));
    assert!(out.answer.is_err(), "the answer is dropped");

    // A regular file cannot pass as the expected empty folder.
    let start_up_file = start_up.replace("\"$d/sessions\"", "");
    let as_file =
        Stub::new("9.9.0", &format!("{start_up_file}; echo s > \"$CLAUDE_CONFIG_DIR/sessions\"; echo 'Tuesday.'"));
    let out = claude_first_use(&as_file, Verdict::Allowed);
    assert_eq!(out.checked, Some(("9.9.0".into(), Verdict::Failed("sessions".into()))));
}

#[test]
fn claude_without_a_login_in_the_check_says_why_and_saves_no_verdict() {
    let stub = Stub::new("9.9.0", "echo 'Not logged in · Please run /login'; exit 1");
    let out = claude_first_use(&stub, Verdict::Allowed);
    let failure = out.answer.expect_err("no login");
    assert_eq!(failure.kind, ErrorKind::Setup);
    assert!(failure.message.contains("cannot read a login saved in the Keychain"), "{}", failure.message);
    assert_eq!(out.checked, None, "the next rewrite checks again");
}

#[test]
fn the_codex_check_watches_its_private_home_and_fails_on_a_database() {
    let start_up = "d=\"$CODEX_HOME\"; echo id > \"$d/installation_id\"; mkdir -p \"$d/tmp\" \"$d/skills/.system\"; \
                    echo a > \"$d/tmp/arg0-macos\"; echo s > \"$d/skills/.system/SKILL.md\"";
    let verdicts = BTreeMap::from([("9.9.0".to_string(), Verdict::Allowed)]);
    let run = |stub: &Stub| {
        codex::rewrite(&[], Some(&verdicts), &stub.program, "m", prompt(), SECRET, &Cancel::default(), &stub.home)
    };
    let clean = Stub::new("9.9.0", &format!("{start_up}; echo 'Tuesday.'"));
    assert_eq!(run(&clean).checked, Some(("9.9.0".into(), Verdict::Passed)));
    let db = Stub::new("9.9.0", &format!("{start_up}; echo t > \"$CODEX_HOME/state_5.sqlite\"; echo 'Tuesday.'"));
    let out = run(&db);
    assert_eq!(out.checked, Some(("9.9.0".into(), Verdict::Failed("state_5.sqlite".into()))));
    assert!(out.answer.is_err());

    // A database that `--version` already makes still fails: the baseline comes before the probe.
    let probe =
        "if [ \"$1\" = --version ]; then echo t > \"$CODEX_HOME/state_5.sqlite\"; echo 'tool v9.9.0'; exit 0; fi";
    let early = Stub::new("9.9.0", "echo 'Tuesday.'");
    let body = early.program.parent().expect("dir").join("body.sh");
    let script = std::fs::read_to_string(&body).expect("body");
    std::fs::write(&body, format!("{probe}\n{script}")).expect("write");
    assert_eq!(run(&early).checked, Some(("9.9.0".into(), Verdict::Failed("state_5.sqlite".into()))));
}

#[test]
fn a_check_run_that_is_stopped_part_way_saves_no_verdict() {
    // Claude Code leaves a session lock when it is stopped; a stopped run proves nothing.
    let stub = Stub::new(
        "9.9.0",
        "mkdir \"$CLAUDE_CONFIG_DIR/sessions\"; echo l > \"$CLAUDE_CONFIG_DIR/sessions/1.json\"; sleep 30",
    );
    let cancel = Cancel::default();
    let flag = cancel.clone();
    let env = stub.home.join("record/env");
    // Cancel only once the session file exists, so the test shows that this file is ignored.
    let waiter = std::thread::spawn(move || {
        for _ in 0..500 {
            let config = std::fs::read_to_string(&env)
                .ok()
                .and_then(|env| env.lines().find_map(|l| l.strip_prefix("CLAUDE_CONFIG_DIR=").map(PathBuf::from)));
            if config.is_some_and(|dir| dir.join("sessions/1.json").exists()) {
                flag.cancel();
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        flag.cancel();
        false
    });
    let verdicts = BTreeMap::from([("9.9.0".to_string(), Verdict::Allowed)]);
    let out = claude::rewrite(&[], Some(&verdicts), &stub.program, "m", prompt(), SECRET, &cancel, &stub.home);
    assert!(waiter.join().expect("waiter"), "the session file was written before the cancel");
    assert_eq!(out.checked, None, "the next rewrite checks again");
    assert_eq!(out.answer.map_err(|f| f.message), Err("Cancelled.".into()));
}
