//! Shared runner for the CLI adapters (Pi, OpenCode, Claude Code, Codex).
//!
//! Each request: a private `0700` temp folder as the working directory (deleted afterwards), the
//! prompt on stdin (argv shows in `ps`), only verified CLI versions, a deadline, cancel that kills
//! the whole process group, and a cheap guard that compares the CLI's data folders before and
//! after the run. Retone never deletes the CLI's own files.

use super::consent::Verdict;
use super::{Cancel, DEADLINE, ErrorKind, Failure, Outcome, answer_cap};
use crate::styles;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::Read;
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread::{self, JoinHandle, sleep};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const VERSION_DEADLINE: Duration = Duration::from_secs(5);
/// A model list can refresh a catalog over the network (Codex).
const LIST_DEADLINE: Duration = Duration::from_secs(30);
/// Codex prints its whole catalog, with each model's instructions.
const LIST_LIMIT: usize = 16 * 1024 * 1024;
/// For `retone --cli-check` only: a version-manager shim (mise, Vite+) can fetch Node into the
/// empty temp `HOME` before the CLI starts, which takes longer than [`VERSION_DEADLINE`].
const PROBE_DEADLINE: Duration = Duration::from_secs(60);
/// Most stderr bytes kept for the error message.
const STDERR_LIMIT: usize = 16 * 1024;

/// Retone's own scratch folder for one request, removed on drop (success, failure or cancel).
pub struct WorkDir(PathBuf);

impl WorkDir {
    pub fn new() -> std::io::Result<Self> {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let nanos = rune_core::time::system_now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        loop {
            let name = format!("retone-{}-{nanos}-{}", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed));
            let path = std::env::temp_dir().join(name);
            // `create` fails if the path exists, so nobody can plant the folder first.
            match std::fs::DirBuilder::new().mode(0o700).create(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        }
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

pub struct Run<'a> {
    /// Shown in messages: "Pi", "OpenCode".
    pub name: &'static str,
    pub program: &'a Path,
    pub verified: &'a [&'a str],
    pub args: Vec<OsString>,
    pub envs: Vec<(&'static str, OsString)>,
    pub data_dirs: Vec<PathBuf>,
    pub stdin: String,
    /// How to check a version that is not in `verified` on its first use (ADR 0012); None refuses it.
    pub first_use: Option<FirstUse<'a>>,
    /// Turns a known failure of this CLI into a message that names the cause.
    pub explain: Option<Explain>,
}

/// Gets the CLI version, whether the first-use check ran, and what the failed run printed
/// (stderr, then stdout). Returns a fixed message for a failure it knows, built only from the
/// version and from names in that output (a provider, a model ID), never from the text.
pub type Explain = fn(version: &str, checking: bool, output: &str) -> Option<String>;

/// The first-use check: one run in a private copy of the CLI's config folder, compared before and after.
pub struct FirstUse<'a> {
    /// The saved verdicts of this CLI by version.
    pub verdicts: &'a BTreeMap<String, Verdict>,
    /// The CLI's own config folder, from which the check links `inputs` into a new private folder.
    /// None when the adapter already points `env` at its own private folder in the work folder
    /// (Codex, OpenCode), with copies of the inputs: the check then watches that folder.
    pub config: Option<PathBuf>,
    /// Paths in the private folder that reaching the model needs, such as the login.
    pub inputs: &'static [&'static str],
    /// Paths in the private folder that the CLI makes on every start in a new folder: `x` a regular
    /// file (an install ID), `x/` an empty folder, `x/**` a folder and everything in it. Each was
    /// checked to hold no text, and all are deleted with the folder. Anything else fails the check.
    pub expected: &'static [&'static str],
    /// The variable that points the CLI at a config folder. `HOME` stays real: a temp `HOME` would
    /// hide a write to the real folders instead of showing it to the runtime guard.
    pub env: &'static str,
}

/// Refuses model IDs that could be read as a flag or hide another argument.
pub fn check_model(name: &str, model: &str) -> Result<(), String> {
    if model.is_empty() || model.starts_with('-') || model.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(t!("provider.exact_model", name = name));
    }
    Ok(())
}

/// Runs the CLI once. `text` is the selection, used only to redact errors.
pub fn execute(mut run: Run, workdir: &WorkDir, text: &str, cancel: &Cancel, home: &Path) -> Outcome {
    // Taken before `--version` too, so a CLI that writes even when asked its version is caught.
    let before = snapshot(&run.data_dirs);
    let mut checked = None;
    let mut accepted = false;
    let answer = version_then_rewrite(&mut run, workdir, text, cancel, &mut checked, &mut accepted);
    // The user accepted that this version saves files (ADR 0013), so a write does not turn it off.
    let wrote_files = changed_dir(&before, &snapshot(&run.data_dirs)).filter(|_| !accepted);
    // A change in the real folders can come from the CLI in another window: no verdict, so the
    // next rewrite checks again. The runtime guard still reports it.
    if wrote_files.is_some() && matches!(checked, Some((_, Verdict::Passed))) {
        checked = None;
    }
    let answer = answer.map_err(|failure| failure.redacted(text, home.to_str()));
    Outcome { answer, wrote_files, checked }
}

fn version_then_rewrite(
    run: &mut Run,
    workdir: &WorkDir,
    text: &str,
    cancel: &Cancel,
    checked: &mut Option<(String, Verdict)>,
    accepted: &mut bool,
) -> Result<String, Failure> {
    let setup = |message: String| Failure::new(ErrorKind::Setup, message);
    let name = run.name;
    let check_failed = |version: &str, entry: &str| {
        Failure::check_failed(version.into(), t!("cli.check_failed", name = name, version = version, entry = entry))
    };
    let version_args = vec![OsString::from("--version")];
    let supported = if run.verified.is_empty() {
        t!("cli.none_verified", name = run.name)
    } else {
        t!("cli.supported", name = run.name, verified = run.verified.join(", "))
    };
    let not_verified =
        |found: &str| setup(t!("cli.not_verified", name = run.name, found = found, supported = supported));
    // A private folder that the adapter owns (Codex, OpenCode) exists before `--version`, so its
    // baseline is taken first: a file that the probe makes counts against the check too.
    let mut own_before = match &run.first_use {
        Some(first_use) if first_use.config.is_none() => {
            let dir = run.envs.iter().find(|(key, _)| *key == first_use.env).map(|(_, own)| PathBuf::from(own));
            dir.map(|dir| {
                let before = deep_snapshot(&dir, first_use);
                (dir, before)
            })
        }
        _ => None,
    };
    let version = match spawn_and_wait(run, workdir, &version_args, "", cancel, VERSION_DEADLINE, usize::MAX) {
        Ok(output) => parse_version(&output).ok_or_else(|| not_verified(t!("cli.unknown_version")))?,
        Err(RunError::Cancelled) => return Err(Failure::cancelled()),
        Err(RunError::Spawn) => return Err(setup(t!("cli.not_found", name = run.name))),
        // Found but broken (a missing `node`, a plugin that crashes): say what it printed.
        Err(RunError::Exited { stderr, .. }) => {
            return Err(setup(t!("cli.version_failed", name = run.name, error = last_error_line(&stderr))));
        }
        Err(RunError::TimedOut) => {
            return Err(setup(t!(
                "cli.version_failed",
                name = run.name,
                error = t!("provider.timeout", seconds = VERSION_DEADLINE.as_secs())
            )));
        }
    };
    let mut private = None;
    if !run.verified.contains(&version.as_str()) {
        let Some(first_use) = &run.first_use else { return Err(not_verified(&version)) };
        match first_use.verdicts.get(&version) {
            Some(Verdict::Passed) => {}
            Some(Verdict::Accepted(_)) => *accepted = true,
            Some(Verdict::Failed(entry)) => return Err(check_failed(&version, entry)),
            Some(Verdict::Allowed) => {
                let temp_folder = |_| Failure::new(ErrorKind::Other, t!("provider.temp_folder"));
                let (dir, before) = match &first_use.config {
                    Some(config) => {
                        let dir = private_config(workdir, config, first_use.inputs).map_err(temp_folder)?;
                        run.envs.push((first_use.env, dir.clone().into_os_string()));
                        let before = deep_snapshot(&dir, first_use).map_err(temp_folder)?;
                        (dir, before)
                    }
                    // The adapter always sets it; a missing one would check nothing, so it is refused.
                    None => {
                        let missing = || Failure::new(ErrorKind::Other, t!("provider.temp_folder"));
                        let (dir, before) = own_before.take().ok_or_else(missing)?;
                        (dir, before.map_err(temp_folder)?)
                    }
                };
                private = Some((dir, before));
            }
            None => {
                return Err(Failure::new_version(
                    version.clone(),
                    t!("cli.new_version", name = run.name, version = version),
                ));
            }
        }
    }
    let answer = rewrite(run, workdir, text, cancel, &version, private.is_some());
    let (Some((dir, before)), Some(first_use)) = (private, &run.first_use) else { return answer };
    // A folder that cannot be read proved nothing: no verdict, so the next rewrite checks again.
    let Ok(after) = deep_snapshot(&dir, first_use) else {
        // Readable again, so the work folder and anything the CLI saved in it are deleted.
        std::fs::set_permissions(&dir, std::os::unix::fs::PermissionsExt::from_mode(0o700)).ok();
        return answer;
    };
    let made = after.iter().find(|(path, stamp)| before.get(*path) != Some(stamp)).map(|(path, _)| path);
    let made = made.or_else(|| before.keys().find(|path| !after.contains_key(*path)));
    // A run that timed out or was cancelled was stopped part way: what it left proves nothing
    // either way (Claude Code leaves its session lock), so no verdict, and the next rewrite
    // checks again. Only a run that finished saves Passed or Failed.
    // Judged from the run's own result, not the cancel flag: a cancel that comes after the CLI
    // exited must not hide what a finished run saved.
    let stopped =
        matches!(&answer, Err(failure) if failure.kind == ErrorKind::Timeout || *failure == Failure::cancelled());
    if stopped {
        return answer;
    }
    if let Some(path) = made {
        let entry = path.strip_prefix(&dir).ok().and_then(|p| p.components().next());
        let entry = entry.map_or_else(|| ".".into(), |c| c.as_os_str().to_string_lossy().into_owned());
        *checked = Some((version.clone(), Verdict::Failed(entry.clone())));
        // The answer is dropped: this version keeps history.
        return Err(check_failed(&version, &entry));
    }
    // A run that failed for another reason did not show a clean answer; the next rewrite checks again.
    if answer.is_ok() {
        *checked = Some((version, Verdict::Passed));
    }
    answer
}

fn rewrite(
    run: &Run,
    workdir: &WorkDir,
    text: &str,
    cancel: &Cancel,
    version: &str,
    checking: bool,
) -> Result<String, Failure> {
    let setup = |message: String| Failure::new(ErrorKind::Setup, message);
    let limit = answer_cap(text) * 4 + 1024;
    match spawn_and_wait(run, workdir, &run.args, &run.stdin, cancel, DEADLINE, limit) {
        Ok(output) => {
            let answer = styles::clean_answer(&strip_ansi(&output));
            if answer.is_empty() {
                Err(Failure::new(ErrorKind::Empty, t!("cli.no_text", name = run.name)))
            } else if answer.chars().count() > answer_cap(text) {
                Err(Failure::too_long(answer))
            } else {
                Ok(answer)
            }
        }
        Err(RunError::Cancelled) => Err(Failure::cancelled()),
        Err(RunError::TimedOut) => {
            Err(Failure::new(ErrorKind::Timeout, t!("provider.timeout", seconds = DEADLINE.as_secs())))
        }
        Err(RunError::Exited { stderr, stdout }) => {
            let explained = run.explain.and_then(|explain| explain(version, checking, &format!("{stderr}\n{stdout}")));
            match explained {
                Some(message) => Err(setup(message)),
                None => Err(Failure::new(
                    ErrorKind::Other,
                    t!("cli.failed", name = run.name, error = last_error_line(&stderr)),
                )),
            }
        }
        Err(RunError::Spawn) => Err(setup(t!("cli.not_found", name = run.name))),
    }
}

/// The installed version, asked with `HOME` set to a temp folder and [`PROBE_DEADLINE`]. For
/// `retone --cli-check`, whose probe must not touch the real data folders (OpenCode logs even
/// `--version` under `~/.local/share`).
pub fn installed_version(program: &Path) -> Option<String> {
    let workdir = WorkDir::new().ok()?;
    let run = Run {
        name: "",
        program,
        verified: &[],
        args: vec![],
        envs: vec![("HOME", workdir.path().as_os_str().to_owned())],
        data_dirs: vec![],
        stdin: String::new(),
        first_use: None,
        explain: None,
    };
    let args = [OsString::from("--version")];
    let output = spawn_and_wait(&run, &workdir, &args, "", &Cancel::default(), PROBE_DEADLINE, usize::MAX).ok()?;
    parse_version(&output)
}

enum RunError {
    Spawn,
    Cancelled,
    TimedOut,
    Exited { stderr: String, stdout: String },
}

/// Runs the CLI's model list command (`run.args`) with the adapter's environment, for the model
/// picker in Settings. No text is sent, so there is no version gate and no runtime guard: a write
/// cannot hold user text, and a CLI service running at the same time (`opencode serve`) changes
/// the data folders on its own.
pub fn list(run: &Run, workdir: &WorkDir) -> Result<String, String> {
    let output = spawn_and_wait(run, workdir, &run.args, "", &Cancel::default(), LIST_DEADLINE, LIST_LIMIT);
    output.map_err(|error| {
        let error = match error {
            RunError::Spawn => return t!("cli.not_found", name = run.name),
            RunError::Exited { stderr, .. } => last_error_line(&stderr),
            RunError::TimedOut => t!("provider.timeout", seconds = LIST_DEADLINE.as_secs()),
            RunError::Cancelled => t!("provider.cancelled").into(),
        };
        t!("cli.list_failed", name = run.name, error = error)
    })
}

/// True when `program` resolves to a file, as a run would find it. Reads the login `PATH`, which
/// can take seconds the first time, so call it on a worker thread.
pub fn is_installed(program: &Path) -> bool {
    // A name that is not found stays bare; is_absolute keeps a file in the current folder out.
    let found = super::login_path::locate(program, super::login_path::login_path());
    found.is_absolute() && found.is_file()
}

fn spawn_and_wait(
    run: &Run,
    workdir: &WorkDir,
    args: &[OsString],
    stdin: &str,
    cancel: &Cancel,
    deadline: Duration,
    stdout_limit: usize,
) -> Result<String, RunError> {
    let login = super::login_path::login_path();
    let program = super::login_path::locate(run.program, login);
    let mut command = Command::new(&program);
    if let Some(path) = super::login_path::child_path(&program, login) {
        command.env("PATH", path);
    }
    command
        .args(args)
        .current_dir(workdir.path())
        .env("NO_COLOR", "1")
        .envs(run.envs.iter().map(|(key, value)| (key, value)))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        // Own process group, so cancel also stops helpers the CLI starts (OpenCode's server).
        .process_group(0);
    let mut child = command.spawn().map_err(|_| RunError::Spawn)?;
    let stdout = reader(child.stdout.take(), stdout_limit);
    let stderr = reader(child.stderr.take(), STDERR_LIMIT);
    if let Some(mut pipe) = child.stdin.take() {
        let input = stdin.to_string();
        // A writer thread, so a CLI that does not read stdin cannot block Retone.
        thread::spawn(move || std::io::Write::write_all(&mut pipe, input.as_bytes()).ok());
    }
    let started = rune_core::time::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if cancel.is_cancelled() => break None,
            Ok(None) if started.elapsed() > deadline => {
                kill_group(&mut child);
                return Err(RunError::TimedOut);
            }
            Ok(None) => sleep(Duration::from_millis(20)),
            Err(_) => break None,
        }
    };
    kill_group(&mut child);
    let Some(status) = status else { return Err(RunError::Cancelled) };
    let out = stdout.join().unwrap_or_default();
    let err = stderr.join().unwrap_or_default();
    if status.success() { Ok(out) } else { Err(RunError::Exited { stderr: err, stdout: out }) }
}

/// Reads a pipe to the end, keeping at most `limit` bytes; the rest is drained so the child
/// never blocks on a full pipe.
fn reader(pipe: Option<impl Read + Send + 'static>, limit: usize) -> JoinHandle<String> {
    thread::spawn(move || {
        let Some(mut pipe) = pipe else { return String::new() };
        let mut kept = Vec::new();
        let mut chunk = [0u8; 8192];
        while let Ok(read) = pipe.read(&mut chunk) {
            if read == 0 {
                break;
            }
            let room = limit.saturating_sub(kept.len());
            kept.extend_from_slice(&chunk[..read.min(room)]);
        }
        String::from_utf8_lossy(&kept).into_owned()
    })
}

/// Stops the child and everything in its process group, and reaps the child.
fn kill_group(child: &mut Child) {
    let group = format!("-{}", child.id());
    Command::new("/bin/kill").args(["-KILL", "--", &group]).stderr(Stdio::null()).status().ok();
    child.kill().ok();
    child.wait().ok();
}

/// The first `x.y.z` in `--version` output, such as "opencode v2.3.0" → "2.3.0".
pub fn parse_version(output: &str) -> Option<String> {
    output.split_whitespace().map(|word| word.trim_start_matches('v')).find_map(|word| {
        let parts: Vec<&str> = word.split('.').collect();
        let numeric = parts.len() == 3 && parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()));
        numeric.then(|| word.to_string())
    })
}

/// Removes terminal escape sequences (`ESC [ … letter`) that some CLIs print despite `NO_COLOR`.
pub fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            out.push(c);
            continue;
        }
        if chars.peek() == Some(&'[') {
            chars.next();
            for c in chars.by_ref() {
                if c.is_ascii_alphabetic() {
                    break;
                }
            }
        }
    }
    out
}

/// The line that names the problem: the last one with "error", else the last non-empty one. A line
/// that is only a path is a pointer to help (Pi ends with its docs), not the problem; a path with
/// a message after it (`/x/y: No such file`) is kept. A home folder can have spaces in its name.
fn last_error_line(stderr: &str) -> String {
    let clean = strip_ansi(stderr);
    let is_path = |line: &str| (line.starts_with('/') || line.starts_with("~/")) && !line.contains(": ");
    let lines: Vec<&str> = clean.lines().map(str::trim).filter(|line| !line.is_empty() && !is_path(line)).collect();
    let line = lines.iter().rev().find(|line| line.to_ascii_lowercase().contains("error")).or(lines.last());
    line.map_or(t!("provider.no_details").into(), |line| line.trim_start_matches("Error:").trim().to_string())
}

/// A `0700` config folder inside the work folder with links to the inputs that exist. Links, not
/// copies: a login token that the CLI refreshes during the check lands in the real file, as in a
/// normal run, so the old token is not left behind there. Pi also locks the real file, which a
/// normal run does too.
fn private_config(workdir: &WorkDir, config: &Path, inputs: &[&str]) -> std::io::Result<PathBuf> {
    let dir = workdir.path().join("config");
    std::fs::DirBuilder::new().mode(0o700).create(&dir)?;
    for input in inputs {
        let source = config.join(input);
        if source.is_file() {
            std::os::unix::fs::symlink(&source, dir.join(input))?;
        }
    }
    Ok(dir)
}

type DeepSnapshot = BTreeMap<PathBuf, (u64, Option<SystemTime>, u64)>;

/// Size, time and a content hash of every entry under `dir`, at every level, as the release gate
/// records them. The inputs are left out (the CLI updates them in a normal run too), and so is
/// the CLI's expected start-up state. Any entry that cannot be read is an error, so a folder the
/// CLI hid cannot pass as empty.
fn deep_snapshot(dir: &Path, first_use: &FirstUse) -> std::io::Result<DeepSnapshot> {
    let mut entries = BTreeMap::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(folder) = pending.pop() {
        for entry in std::fs::read_dir(&folder)? {
            let entry = entry?;
            let path = entry.path();
            let relative = path.strip_prefix(dir).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
            let meta = std::fs::symlink_metadata(&path)?;
            // Typed, so a file cannot pass as an expected folder: `x` is a regular file, `x/` an
            // empty folder (what it holds is still checked), `x/**` a folder and all in it.
            let mut skip_all = false;
            let mut skip = first_use.inputs.contains(&relative.as_str());
            for item in first_use.expected {
                if let Some(folder) = item.strip_suffix("/**") {
                    let inside = relative.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'));
                    skip_all |= inside || (relative == folder && meta.is_dir());
                } else if let Some(folder) = item.strip_suffix('/') {
                    skip |= relative == folder && meta.is_dir();
                } else {
                    skip |= relative == *item && meta.is_file();
                }
            }
            if skip_all {
                continue;
            }
            if meta.is_dir() {
                pending.push(path.clone());
            }
            if skip {
                continue;
            }
            let hash = if meta.is_file() {
                let mut hasher = std::collections::hash_map::DefaultHasher::new();
                std::hash::Hash::hash(&std::fs::read(&path)?, &mut hasher);
                std::hash::Hasher::finish(&hasher)
            } else {
                0
            };
            // A folder counts by its path only, as in the release gate: its time also changes when
            // an entry is made and deleted again, or when expected state is made inside it.
            let stamp = if meta.is_dir() { (0, None, 0) } else { (meta.len(), meta.modified().ok(), hash) };
            entries.insert(path, stamp);
        }
    }
    Ok(entries)
}

type Snapshot = BTreeMap<PathBuf, Option<(u64, SystemTime)>>;

/// Size and modification time of each data folder and its top-level entries. A new file inside
/// a subfolder changes that subfolder's time, so one level covers new sessions cheaply.
fn snapshot(dirs: &[PathBuf]) -> Snapshot {
    let mut entries = Snapshot::new();
    let stamp = |path: &Path| std::fs::symlink_metadata(path).ok().and_then(|m| Some((m.len(), m.modified().ok()?)));
    for dir in dirs {
        entries.insert(dir.clone(), stamp(dir));
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            entries.insert(entry.path(), stamp(&entry.path()));
        }
    }
    entries
}

/// The data folder in which something changed, if any.
fn changed_dir(before: &Snapshot, after: &Snapshot) -> Option<PathBuf> {
    let changed = after.iter().find(|(path, stamp)| before.get(*path) != Some(stamp)).map(|(path, _)| path);
    let removed = before.keys().find(|path| !after.contains_key(*path));
    let path = changed.or(removed)?;
    Some(after.keys().chain(before.keys()).find(|dir| path.starts_with(dir)).unwrap_or(path).clone())
}

#[cfg(test)]
#[path = "cli_tests.rs"]
mod tests;
