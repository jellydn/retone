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
