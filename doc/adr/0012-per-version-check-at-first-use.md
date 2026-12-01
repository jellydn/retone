# 0012. Check a new CLI version at first use

Date: 2026-12-01

## Status

Accepted. Supersedes in part [ADR 0004](0004-providers-without-history.md): a new CLI version no longer needs a Retone release.

## Context

ADR 0004 accepts only the CLI versions in each adapter's `VERIFIED` list. Each new version needs `scripts/cli-history-check.sh` on a real Mac, a code change and a release. Pi ships often, and each version blocks users until Retone catches up: Pi 1.7.0 blocked Retone 1.0.0 users until 1.0.1.

The release gate cannot run in the app as it is:

- It runs `cargo build` and needs the source tree.
- It sends 5 sample rewrites to the user's model without a request from the user.
- It compares all of `~/.pi/agent` before and after. A Pi session in a terminal at the same time changes that folder, so the check fails for a reason that has nothing to do with Retone.

## Decision

A version that is not in `VERIFIED` and has no saved verdict gets a check on its first rewrite. The check uses the rewrite that the user asked for, in a private copy of the CLI's config folder.

1. **Private config folder.** Retone makes a `0700` folder in its temp folder and links in only the files the CLI needs to reach the model:
   - Pi: `auth.json`, `models.json`, `models-store.json` and `settings.json` from `~/.pi/agent`. Retone points `PI_CODING_AGENT_DIR` at the copy. The folder comes from `PI_CODING_AGENT_DIR` when it is set, as in a normal run. Pi makes `models-store.json` when it is missing, so it is an input too. The inputs are links, not copies: a login token that Pi refreshes during the check then reaches the real `auth.json`, as in a normal run, and the real file does not keep an old token that the refresh made invalid. Pi locks the real file, as a normal run does.
   - OpenCode: its config and `auth.json`, with every `XDG_*` folder in the temp folder (the adapter already moves `XDG_DATA_HOME`).
   - Claude Code: `settings.json` in a private `CLAUDE_CONFIG_DIR`. The login stays in the Keychain.

   `HOME` and `TMPDIR` stay as they are. A temp `HOME` would hide a write to the real folders instead of showing it to the runtime guard (point 3). Node writes its compile cache under `TMPDIR`, which is not history and is outside the private folder. This is the Codex adapter's private `CODEX_HOME`, used for each CLI during the check.
2. **Proof.** Before and after the run, Retone records path, size, time and a content hash of every file in the private folder, at every level (as the release gate does). Any new, changed or removed file, apart from the inputs, fails the check. A folder that cannot be read after the run gives no verdict, and the next rewrite checks again. The adapter's flags do not change.
3. **Writes outside the copy.** The runtime guard still watches the real data folders during the check. A CLI that finds the real home some other way (for example `getpwuid`, not `HOME`) shows up there. A change there makes the result *unclear*, not *fail*, because a CLI in another window can cause it. Retone keeps no verdict and checks again on the next rewrite.
4. **Answer.** On a pass, the popup shows the answer as usual. On a fail, Retone drops the answer and shows the typed Setup error: "Pi 1.8.0 saved files during Retone's check (sessions/…). Retone turned off this version." The private folder is deleted in both cases, so the text does not stay on disk.
5. **Consent.** The first rewrite with a new version asks once: "Pi 1.8.0 is new to Retone. Retone checks it on this rewrite in a private folder, and turns it off if it saves anything." This joins the existing per-provider and per-model consent. Cancel sends nothing.
6. **Saved verdict.** Prefs key `cli_verdicts`, for example `{"pi": {"1.8.0": {"result": "pass", "adapter": 3}}}`. `adapter` is a constant in each adapter that goes up when its flags or environment change, so an old verdict does not cover new flags. Retone saves no text and no paths from the text. A new version string gets a new check. Settings shows the verdict and has **Check again**.
7. **Errors only on failure.** A version that is new to Retone gets the check, not an error. Errors stay for a failed check, a version string that Retone cannot read (it cannot be saved as a verdict), a missing CLI, and the runtime guard.
8. **Scope.** Pi first. OpenCode and Claude Code follow, each with its own config inputs. Codex stays refused until a separate decision ([ADR 0004](0004-providers-without-history.md)).
9. **`VERIFIED` stays** as the versions the release gate proved. They need no check. `scripts/cli-history-check.sh` stays the release gate for those lists.

## Consequences

- New Pi, OpenCode and Claude Code versions work without a Retone update, after one consent.
- No extra model call: the check is the user's own rewrite. There is also no snapshot of the real `~/.pi/agent`, so other Pi use does not fail the check.
- The check proves less than the release gate: one run, not 5, and a CLI could write only on some runs. The runtime guard on later runs still turns the provider off when it sees a write, and that also changes the saved verdict to fail.
- After a pass, later runs use the real config folder as verified versions do. They do not use the private copy, so user settings that change after the check (a new extension, a hook) are covered only by the adapter's flags and the runtime guard, as today.
- The check's folder holds only links to the inputs, never a copy of `auth.json`. It is `0700` and deleted afterwards.
- New UI text: the per-version consent, the failed-check error, the unclear note, and the verdict row in Settings.

## Answers to the open questions

- **Later runs use the real config folder**, as verified versions do. A private folder on every run adds work and risk to each rewrite for no extra proof. The adapter's flags and the runtime guard cover later runs.
- **One clean run is enough.** Every later run still has the runtime guard, which turns the provider off on a write. Each extra checked run would also be a rewrite the user asked for, so a stricter rule would only delay the first answer.

## Evidence (Pi 1.7.0, real Mac, with an empty verified list)

- 3 of 3 checked rewrites passed, and no file changed in the real `~/.pi/agent`.
- With a wrapper that removed `--no-session`, the check failed with `sessions`, dropped the answer, and the session stayed in the private copy, which was deleted.

## Amendment (2026-12-01): every CLI, and expected start-up state

Status: proposed with the pull request that adds it.

- **Scope.** The check now covers OpenCode, Claude Code and Codex too (point 8). Codex is no longer refused without a check: it gets one, and the check decides.
- **Private folder of the adapter.** OpenCode and Codex already run every time with private folders in the work folder (ADR 0004, PR #35). Their check watches those folders (`OPENCODE_CONFIG_DIR`, `CODEX_HOME`) instead of making a new one. Their inputs are the copies in those folders: OpenCode's config and `auth.json`, Codex's `auth.json`.
- **Expected start-up state.** A CLI that starts in an empty config folder makes some files before it sends anything. Each adapter lists those files; the check leaves them out, and fails on any other file. An entry goes on a list only after a run on a real Mac shows that it holds no text (a search for a marker in the prompt, in every file). Each entry is typed: `x` is a regular file, `x/` an empty folder (a file inside it still fails the check), and `x/**` a folder and everything in it. So a file cannot pass as an expected folder.
  - Claude Code 2.1.332: `.claude.json` (install and user IDs), `.last-cleanup` (a timestamp; made on acx-mac, not on m1-mac), `backups/**`, `plugins/**` (a usage row with a random ID) and an empty `sessions/`.
  - Codex 0.172.0: `installation_id`, `tmp/**` and `skills/**` (its bundled skills). Its SQLite databases (`state_5`, `logs_2`, `memories_1`, `goals_1`, `queue_1`) are **not** on the list: their tables can hold prompts. So Codex 0.172.0 fails the check (`goals_1.sqlite`), and Retone does not use it. To allow Codex needs a separate decision, for example a check that reads the tables.
  - OpenCode 2.4.2: `data/opencode/log/**` (run metadata, as in spike S6) and an empty `data/opencode/repos/`.
- **Folders count by path.** In the check, a folder counts by its path only, not its time, as in the release gate.
- **Claude Code login.** In a private `CLAUDE_CONFIG_DIR`, Claude Code looks for its Keychain login under another name, so only a token in `settings.json` works during the check. With a Keychain login the check reports "found no login", keeps no verdict, and the next rewrite checks again.

Evidence (m1-mac, 2026-12-01):

- Claude Code 2.1.332, with a local model through `settings.json`: the first-use check passed in 2 of 2 runs. The release gate (`scripts/cli-history-check.sh claude haiku 5`) **failed**: every run rewrites `plugins/store/cc-plugin-agents-md_builtin-*.json` in the real config folder (the usage row, a new random ID, no text). `DISABLE_TELEMETRY` and `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC` do not stop it. So 2.1.332 is not in `VERIFIED`. Without `CLAUDE_CODE_DISABLE_AUTO_MEMORY=1` (now set), it also made `projects/<folder>/memory` on every run.
- Codex 0.172.0: the first-use check failed (`goals_1.sqlite`) in 2 of 2 runs. The release gate showed no change in `~/.codex`, but it is not complete: there is no Codex login on this Mac (401).

Evidence (acx-mac, 2026-12-01, a second Mac with other logins):

- Claude Code 2.1.332: the first-use check failed on `.last-cleanup` (an ISO timestamp, no text) before this file was on the list. The release gate failed: the gateway in `settings.json` was down, so all 5 runs timed out, and Claude left start-up files in `~/.claude` (`.last-cleanup`, `plugins/.last_inuse_sweep`, the same `plugins/store` usage row, `plugins/cache/*/.in_use/<pid>`, and `sessions/<pid>.json` with its `.key`). None of the 80 changed files held a marker from the prompt. No run reached a model, so this shows start-up state only.
- Codex 0.172.0 (ChatGPT login): the first-use check failed (`goals_1.sqlite`) in 2 of 2 runs, as expected. The release gate had 5 of 5 answers but failed on `~/.codex/logs_2.sqlite-wal` and `-shm`. Only the user's own Codex app-server daemon had the WAL open, and no prompt marker was in it. So the daemon is the likely cause, not proved; a clean gate needs the daemon stopped.
- Pi 1.7.0, a model with no login: "Pi 1.7.0 has no login for anthropic. Run pi in Terminal and use /login, or switch model."
- OpenCode 2.4.3: no verdict, because the free models are at their usage limit.

## Amendment (2026-12-01): a run that is stopped saves no verdict

Accepted by the user. A check run that times out or is cancelled saves no verdict, even when it left files in the private folder: a CLI stopped part way can leave a lock or session file (Claude Code 2.1.332 leaves `sessions/<pid>.json`), which proves nothing about a finished run. The consent stays, so the next rewrite runs the check again. Only a run that finished saves a verdict: Passed when it gave an answer and saved nothing unexpected, Failed when it saved something unexpected.
## Amendment (2026-12-01): Claude Code 2.1.332 verified

Accepted by the user. The release gate for Claude Code leaves out Claude's start-up state, which holds no text: `plugins/store/` (the usage row), `.last-cleanup`, `plugins/.last_inuse_sweep` and `plugins/cache/*/.in_use/<pid>`. A session file, a `projects/` entry or any other file still fails the gate.

Evidence (acx-mac, Claude Code 2.1.332, OmniRoute gateway through `settings.json`): 5 of 5 rewrites answered; the only changed file was `plugins/store/cc-plugin-agents-md_builtin-*.json` (the usage row; no prompt marker). The first-use check passed 2 of 2. So 2.1.332 is in `VERIFIED`.
