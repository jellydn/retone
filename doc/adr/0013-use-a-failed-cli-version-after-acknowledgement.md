# 0013. Use a CLI version that failed its check, after the user acknowledges it

Date: 2026-12-11

## Status

Accepted. Amends [ADR 0004](0004-providers-without-history.md) and [ADR 0012](0012-per-version-check-at-first-use.md): a version that failed the first-use check is no longer always refused.

## Context

ADR 0012 refuses a CLI version that saved files during its first-use check. Codex 0.172.0 always fails, because it writes SQLite databases (`goals_1.sqlite`, `state_5.sqlite`) that can hold prompts. A user who wants Codex or a newer Claude Code had no way to use it, even when they accept that the CLI keeps its own files. Those users already send the text to a third party (OpenAI, Anthropic, or the CLI's model provider), and the CLI's own history is the same history they get when they use that CLI in Terminal.

Retone's rule stays that **Retone** writes no text to disk. This decision is about what a third-party CLI may keep after the user agrees.

## Decision

1. **A failed check offers Use anyway.** The failure is its own kind (`CheckFailed`), not a Setup error. The popup says what the CLI saved and that those files can hold the text: "Codex 0.172.0 saved files during Retone's check (goals_1.sqlite). Those files can hold the text you rewrite, so Retone does not use this version." The hint says "Use anyway lets it keep those files. Undo in Settings → Privacy."
2. **Only a click accepts.** **Use anyway** is a button with no shortcut. ↩ opens the model picker, so a key press never accepts history.
3. **Saved per version and adapter revision.** The verdict becomes `Accepted(entry)` in `cli_verdicts`, next to `Passed` and `Failed`. A new CLI version, or a new adapter revision, gets a new check and asks again.
4. **An accepted version runs as a verified one does**, with the adapter's flags and the real config folder, without the private check folder.
5. **The runtime guard does not turn an accepted version off.** Its writes to the CLI's data folders are what the user accepted. The guard still turns off every version the user did not accept.
6. **Undo.** Settings → Privacy shows "0.172.0: saved files (goals_1.sqlite), used anyway." **Check again** forgets the verdict, so the next rewrite checks the version again.
7. **Nothing else changes.** Retone still saves no text: not in prefs, logs or crash output. A version Retone cannot read is still refused, because it cannot be saved as a verdict. `VERIFIED` and `scripts/cli-history-check.sh` stay the release gate.

## Consequences

- Codex and other CLI versions that keep state can be used after one acknowledgement.
- For an accepted version, the CLI's own files can hold the selected text and the answer. Retone does not delete them; the user manages them as they would for the CLI in Terminal.
- The no-history promise now has an exception that the user turns on per CLI version. The "No writing history" row in Settings describes Retone's own storage, which is unchanged.
- New UI text: the failed-check message, its hint, **Use anyway**, and the accepted row in Settings.
