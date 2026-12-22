## Retone 1.0.7 — 2026-12-22

- **The popup says when the model is loading.** A large model can take 10 to 20 s to load before its first token. After 5 s without a reply, the popup now says **Waiting for the model to load…** instead of a plain "Rewriting…". Esc and Retry still stop the request at once. The 60 s limit does not change.
- **A local server that cannot load the model fails in 15 s, not 60 s.** If Llama.app cannot start a model (for example after Homebrew upgraded `llama.cpp` while it ran), it keeps the request open and never answers. Retone now asks the server for the model's state after 15 s and stops with a message that says to restart the server or Llama.app. A model that reports "loading" keeps the full 60 s. Servers that report no state (Ollama, LM Studio, llama-server) are not affected.
- **OpenCode logins stored in its database now work.** OpenCode 2.5.1 keeps logins in `opencode.db` and ignores `auth.json` when the database is in memory, so Retone's OpenCode runs saw no login. Retone now reads the stored API keys and passes them in its private config, which it deletes after the run. OAuth logins (such as OpenCode Go or GitHub Copilot) still cannot reach an in-memory database, so they do not work yet.
- **`retone --cli-check --program PATH`** checks one named install. A login shell can find an older OpenCode before the one you use; this option, and `CLI_PROGRAM` in `scripts/cli-history-check.sh`, gate the install you name.
- **Pi 1.9.1 is verified** for no-history use, next to 1.5.2 to 1.7.0.
- **Guide:** Llama.app needs a restart after a `brew upgrade` of `llama.cpp`; pick Gemma 4 E4B on a Mac that serves another Mac over Tailscale while a VM or other large apps run.
- **Updated Rune and dependencies.**

Not verified yet in this release: **OpenCode 2.5.1**. Its no-history check did not finish, because every free OpenCode model was at its limit or down. It runs only after you press **Use anyway**, as in 1.0.6.

Still ad-hoc signed: grant Accessibility again after each update (System Settings → Privacy & Security → Accessibility: remove Retone, then add it again).

## Retone 1.0.6 — 2026-12-11

- **Use a CLI version that failed Retone's check, if you choose to.** When a CLI version saves files during Retone's check (for example Codex 0.172.0 saves SQLite databases that can hold prompts), the popup now names those files and offers **Use anyway**. Only a click accepts it; ↩ opens the model picker. Retone saves the choice for that version only, so a new version is checked again. That CLI can then keep the files it saves, which can include your text. Retone itself still saves no text. Undo it in Settings → Privacy → **Check again**.
- **Clearer failed-check message.** It now says that the saved files can hold the text you rewrite.

Not tested yet in this release: **Use anyway** with a real Codex login (unit tests cover the flow).

Still ad-hoc signed: grant Accessibility again after each update (System Settings → Privacy & Security → Accessibility: remove Retone, then add it again).

## Retone 1.0.5 — 2026-12-11

- **Faster Local AI with models that think anyway.** Local requests now also send `thinking_budget_tokens: 0`, next to `reasoning_effort: "none"`. llama-server and Llama.app use it to stop models that ignored the old switch. gpt-oss-20b now takes 1.9 s per rewrite (was 6.4 s) and LFM 2.5 24B-A2B about 1.2 s (was 6 to 18 s). Other servers ignore the field.
- **Recommended local models by memory.** The guide now names a pick for each Mac: Gemma 4 E4B for 16 GB, Gemma 4 26B-A4B for 32 GB, with first-token times, speed and memory from a bench on an M1 Max.
- **Updated Rune and dependencies.**

Still ad-hoc signed: grant Accessibility again after each update (System Settings → Privacy & Security → Accessibility: remove Retone, then add it again).

## Retone 1.0.4 — 2026-12-01

- **Automatic updates (DMG and ZIP installs).** Retone now checks for updates once a day, or when you choose **Check for Updates…** in the menu-bar item. It asks before it installs one, and replaces the app in place. The feed is https://jellydn.github.io/retone/appcast.xml.
- **Signed with Retone's own key.** Sparkle installs an update only when its EdDSA signature matches the key built into Retone. Apple does not notarize these updates.
- **Homebrew installs do not change.** They never update themselves: use `brew update && brew upgrade --cask retone`.

**Upgrade from 1.0.3 or earlier once by hand:** those versions have no updater. Download the DMG below (or use Homebrew). Later versions then come automatically.

Still ad-hoc signed: grant Accessibility again after each update, also after an automatic update (System Settings → Privacy & Security → Accessibility: remove Retone, then add it again).

## Retone 1.0.3 — 2026-12-01

- **New Claude Code, Codex and OpenCode versions get a check, not an error.** Like Pi in 1.0.2, the first rewrite with a version Retone has not verified asks once: press **Check this version**. Retone runs that rewrite with a private config folder, which it deletes afterwards. It keeps the answer only if the CLI saved nothing there apart from a short list of start-up files that hold no text (such as an install ID or a run log). Settings → Privacy lists each checked version, with **Check again**. The provider list (⌘P) and the Settings rows for these CLIs lead to this check instead of the old "not verified" error.
- **Claude Code 2.1.332 verified** for no-history use, next to 2.1.66. Claude Code now runs with auto memory off (`CLAUDE_CODE_DISABLE_AUTO_MEMORY`); 2.1.332 kept a memory folder per run without it.
- **Codex 0.172.0 fails the check**: it saves SQLite databases that can hold prompts, so Retone does not use it.
- **Clearer Pi errors.** A model whose provider has no login now says "Pi 1.6.0 has no login for opencode-go. Run pi in Terminal and use /login, or switch model.", not a path to Pi's docs. A model Pi does not know says so too.
- **A check that did not finish saves no result.** When a checked rewrite times out or is cancelled, Retone keeps no verdict and checks again on the next rewrite.

Still ad-hoc signed without automatic updates: grant Accessibility again after updating (System Settings → Privacy & Security → Accessibility: remove Retone, then add it again).

Update: `brew update && brew upgrade --cask retone`, or download the DMG below.

## Retone 1.0.2 — 2026-12-01

- **New Pi versions work without a Retone update.** The first rewrite with a Pi version Retone has not verified asks once: press **Check this version**, and Retone runs that rewrite with a private config folder for Pi. If Pi saves nothing, Retone keeps the answer and remembers the version. If Pi saves a file, Retone drops the answer and does not use that version. Settings → Privacy lists the checked versions, with **Check again**.
- **Pick a model from a list.** Settings → Provider shows the models each CLI offers under the Model field: Pi and OpenCode list theirs, Codex shows its own picker's models, and Claude Code offers `haiku`, `sonnet` and `opus`. Type to filter, then press one.
- **Installed CLIs show in the provider list (⌘P).** Claude Code, OpenCode or Codex with no saved model now get a row that opens Settings → Provider to choose one. Codex still needs a verified version before Retone runs it.

Not tested yet in this release: pressing **Check this version** in the running app (unit tests and a run with the real Pi 1.7.0 cover the check).

Still ad-hoc signed without automatic updates: grant Accessibility again after updating (System Settings → Privacy & Security → Accessibility: remove Retone, then add it again).

Update: `brew update && brew upgrade --cask retone`, or download the DMG below.

## Retone 1.0.1 — 2026-12-01

- Pi 1.7.0 verified for no-history use, next to Pi 1.5.2, 1.6.0 and 1.6.1. Before, Retone 1.0.0 refused Pi 1.7.0 with "Pi 1.7.0 is not verified for no-history use".
- The README now has a GIF demo of a rewrite in TextEdit.

Still ad-hoc signed without automatic updates: grant Accessibility again after updating (System Settings → Privacy & Security → Accessibility: remove Retone, then add it again).

Update: `brew update && brew upgrade --cask retone`, or download the DMG below.

## Retone 1.0.0 — 2026-11-29

The first stable release. Retone rewrites the selected text in any Mac app, with your own hotkey or the right-click menu, and keeps your text off provider history.

- **Text styles**: Clear, Fix, Summarize, Bullets and TL;DR on number keys 1 to 5, and **More** on 6 (Concise, Professional, Technical, Simplify, Expand and your own). Each style can have its own hotkey.
- **Right-click menu (macOS Services)**: Fix Spelling and Grammar, Improve Writing, Summarize, Bullet Points and TL;DR. Turn it on or off in **Settings → General → Right-click menu**.
- **Local AI**: any OpenAI-compatible server, such as Llama.app, llama.cpp, Ollama or LM Studio. Servers on your LAN or Tailscale are off by default; turn on **Allow LAN and Tailscale servers** to use them.
- **CLI providers**: Pi, OpenCode and Claude Code, each verified for no-history use. Retone refuses a CLI version that did not pass the no-history check, and refuses Codex.
- **Streaming preview**: answers show in the popup as they arrive, with a word diff of what changed.
- **Retry gives a different version** of the rewrite, not the same text again.
- **Recommended models**: three small local models that passed Retone's style benchmark (`scripts/model-bench.sh`), with **Use** to fill in the model ID.

Known limits:

- Ad-hoc signed: grant Accessibility again after each update (System Settings → Privacy & Security → Accessibility: remove Retone, then add it again). No automatic updates yet.
- macOS only (Apple Silicon, macOS 14 or later). Windows and Linux support is tracked in [#71](https://github.com/jellydn/retone/issues/71).
- The README has no GIF or video demo yet.

Install: see the [README](https://github.com/jellydn/retone#installation), or download the DMG below. Update: `brew update && brew upgrade --cask retone`.

## Retone 0.1.0-beta.17 — 2026-11-27

- New **Settings → General → Right-click menu (macOS Services)** switch, on by default. Turn it off and Retone ignores its right-click items (Fix Spelling and Grammar, Improve Writing, Summarize, Bullet Points and TL;DR). macOS does not let an app hide its own Services items, so when the switch is off, Settings shows **Open Keyboard Settings**: there, click **Keyboard Shortcuts › Services › Text** and turn off the Retone items to remove them from the menu.

Not tested yet in this release: a right-click request that arrives while the switch is off, in a real app (unit tests and rendered scenes cover the switch).

Still ad-hoc signed without automatic updates: grant Accessibility again after updating (System Settings → Privacy & Security → Accessibility: remove Retone, then add it again).

Update: `brew update && brew upgrade --cask retone`, or download the DMG below.

## Retone 0.1.0-beta.16 — 2026-11-27

- **Retry now gives a different version.** Before, ⌘R sent the same request again and often got exactly the same text. Now Retry shows the model its last answer and asks for a different version, for every provider. Local AI also gives the model more freedom and a new seed on a retry. The first rewrite in a style is unchanged.
- **Errors say how to fix them.** A failed rewrite now shows a hint and the buttons that help, not only Retry: **Other style**, **Switch model**, **Open Settings** (a wrong API key, or a CLI that is missing or not verified) and **Retry**. **Enter** runs the main button.
- **Answer too long:** when you select a question or a request (for example a link and "tell me more about this video"), a small model can answer it instead of rewriting it, and Retone drops the long answer. The popup now says that Retone rewrites text and does not answer it, follow it or open links, and suggests another style or a recommended model. **Show answer** (Enter or ⌘D) shows the dropped answer for **Copy only**; Replace stays off.

Not tested yet in this release: the new error buttons in a real app (unit tests and rendered scenes cover them), and LFM3 models (not installed on the test Mac).

Still ad-hoc signed without automatic updates: grant Accessibility again after updating (System Settings → Privacy & Security → Accessibility: remove Retone, then add it again).

Update: `brew update && brew upgrade --cask retone`, or download the DMG below.

## Retone 0.1.0-beta.15 — 2026-11-27

- New **TL;DR** style: a short summary of long text that you can scan. You get a `TL;DR` line (with the text's own title, if it has one), the main point in one sentence, 3 to 6 labeled key takeaways and one closing line. For a text of less than about 150 words, you get only the main point in one sentence. TL;DR never adds facts, names or numbers. Like Summarize, **Enter** copies the result and **⌘Enter** replaces the selection.
- Cleaner style picker: the popup now shows one row, **1 Clear · 2 Fix · 3 Summarize · 4 Bullets · 5 TL;DR · 6 More**. **More** lists the other styles (Concise, Professional, Technical, Simplify, Expand and your own). Choose with ↑↓ and Enter, or with a number. When the current style is in More, the 6th chip shows its name. Your default style and style shortcuts do not change.
- Right-click menu: a 5th item, **Retone: TL;DR**. The README now explains how to use the right-click menu and how to turn its items on.
- For developers: `retone --eval-styles` checks the TL;DR form and has a 5th, longer sample (`report`). Pass rates in `scripts/model-bench.sh` are not directly comparable with earlier results.

Not tested yet in this release: the TL;DR right-click item and the More list in a real app (unit tests and rendered scenes cover them).

Still ad-hoc signed without automatic updates: grant Accessibility again after updating (System Settings → Privacy & Security → Accessibility: remove Retone, then add it again).

Update: `brew update && brew upgrade --cask retone`, or download the DMG below.

## Retone 0.1.0-beta.14 — 2026-11-27

- New **Settings → Provider → Recommended models**: three small local models that passed Retone's style checks on an Apple M1 Max. Fastest: Qwen2.5 3B (0.6 s a rewrite). Smallest download: Llama 3.2 3B (2.0 GB). Best quality: Qwen2.5 7B (99% of the checks). **Use** fills in the model ID for your server (Ollama, Llama.app, llama.cpp or LM Studio); click **Save** to keep it.
- Local AI now asks the server not to think before it answers (`reasoning_effort: "none"`). Models that think, such as Qwen3.5, Gemma 4 and Granite 4.2, now answer in about 1 s. Before, they took 5 to 50 s, because Retone waits for the thinking to end. LFM2.5 and gpt-oss still think first, and take about 6 s.
- Expand: after each point of your text, the answer adds one sentence that explains it, and the length now follows your text more closely. In the checks, Qwen2.5 7B passed Expand 92% of the time (before: 25%), and Llama 3.2 3B 92% (before: 67%).
- For developers: `scripts/model-bench.sh` runs `retone --eval-styles` on each local model and ranks them: fastest, smallest, then best quality ([how to run it](bench/README.md)). `--eval-styles` gets `--runs` and `--json`, and fails a Fix answer that leaves an error unchanged.

Not tested yet in this release: `reasoning_effort` with LM Studio and Ollama (tested with llama-server, which Llama.app also uses; servers that do not know it should ignore it).

Still ad-hoc signed without automatic updates: grant Accessibility again after updating (System Settings → Privacy & Security → Accessibility: remove Retone, then add it again).

Update: `brew update && brew upgrade --cask retone`, or download the DMG below.

## Retone 0.1.0-beta.13 — 2026-11-26

- Clipboard: when an app is slow to answer Retone's ⌘C and the copy lands after Retone stopped waiting, Retone now puts your clipboard back. Before, the selected text could stay on your clipboard. Retone watches for such a late copy for 2 seconds, also after you close the popup.
- Pi 1.6.1 is verified for no-history use, next to Pi 1.5.2 and 1.6.0.
- For developers: `retone --cli-check` waits longer for the CLI version, so a version-manager shim that installs Node first no longer stops the check.

Not tested yet in this release: the late-copy restore in a real slow app (a unit test covers it).

Still ad-hoc signed without automatic updates: grant Accessibility again after updating (System Settings → Privacy & Security → Accessibility: remove Retone, then add it again).

Update: `brew update && brew upgrade --cask retone`, or download the DMG below.

## Retone 0.1.0-beta.12 — 2026-11-26

- CLI providers (Pi, OpenCode, Claude Code, Codex) now start when you open Retone from Finder or the Dock. Retone reads your login shell's PATH and also looks in the usual install folders (`~/.bun/bin`, `~/.local/bin`, `~/.npm-global/bin`, `~/Library/pnpm`, `~/.volta/bin`, `/opt/homebrew/bin`, `/usr/local/bin`). Before, it saw only the short system PATH and showed "not found".
- New **Settings → Provider → Program** field: set the full path to a CLI that Retone cannot find by itself.
- When a CLI is found but does not start, Settings now shows "was found but did not start" with the CLI's own error line, not only "Cannot run".
- Pi 1.6.0 is verified for no-history use, next to Pi 1.5.2.
- Local AI: a new preset for [Llama.app](https://llama.app) (`http://127.0.0.1:9931/v1`), next to Ollama, LM Studio and llama.cpp.
- Local AI errors are now shortened and cleaned like CLI errors, so a server message cannot show your selected text or home folder.
- The hotkey test in Settings answers only the main shortcut. Before, a style shortcut or a Services request during the test was taken as the test press.

Still ad-hoc signed without automatic updates: grant Accessibility again after updating (System Settings → Privacy & Security → Accessibility: remove Retone, then add it again).

Update: `brew update && brew upgrade --cask retone`, or download the DMG below.

## Retone 0.1.0-beta.11 — 2026-11-24

- Right-click menu: select text in any app, then right-click → Services → **Retone: Fix Spelling and Grammar**, **Improve Writing**, **Summarize** or **Bullet Points**. The Retone popup opens with a preview. Nothing changes until you press Copy or Replace. Replace needs Accessibility and the same text still selected; without it, only Copy is offered. If the items do not show, turn them on in System Settings → Keyboard → Keyboard Shortcuts → Services → Text.
- New styles in the popup: Simplify, Fix (spelling and grammar), Summarize, Expand and Bullets, next to Clear, Concise, Professional and Technical. The picker now has two rows: keys 1–9 pick a style and 0 picks Custom.
- Summarize and Expand change the meaning of your text, so ↩ copies the answer and ⌘↩ replaces it.
- Expand: when the answer is more than twice as long as your text, the popup shows a note and offers ⌘R to try again. Retone never cuts the answer.
- Your default style and style shortcuts are now saved by name, not by position, so they stay on the right style when styles are added. If you go back to an earlier version, set them again.
- For developers: the build works again after a Rune update moved only some of its crates (the `[patch.crates-io]` pins now match).

Not tested yet in this release: Replace from the Services menu (the popup and the Replace button were checked in TextEdit), the Services menu in Safari, Chrome and Slack, the Services menu without Accessibility, and a Services request when Retone is not running.

Still ad-hoc signed without automatic updates: grant Accessibility again after updating (System Settings → Privacy & Security → Accessibility: remove Retone, then add it again).

Update: `brew update && brew upgrade --cask retone`, or download the DMG below.

## Retone 0.1.0-beta.10 — 2026-11-23

- VoiceOver: every help line in Settings is now read aloud with its row, including warnings and errors. Before, VoiceOver read only the row titles.
- VoiceOver hint: when your rewrite shortcut or a style shortcut uses ⌃⌥ (for example a Hyper key), Settings now says "With VoiceOver on, press VO-Tab first." VoiceOver uses ⌃⌥ for its own commands, so press VO-Tab to pass the shortcut to Retone.
- VoiceOver now reads the popup's rewrite area as text (it was an unknown element).
- For developers: the CLI provider tests no longer fail at random on macOS, and they run in under a second.

Tested with VoiceOver speech on: the popup reads the original text, the rewrite, the Retry, Copy and Replace buttons, and says "Rewrite ready" when a rewrite is done.

Still ad-hoc signed without automatic updates: grant Accessibility again after updating (System Settings → Privacy & Security → Accessibility: remove Retone, then add it again).

Update: `brew update && brew upgrade --cask retone`, or download the DMG below.

## Retone 0.1.0-beta.9 — 2026-11-23

- The preview highlights the changed words: removed words in the original, new words in the rewrite.
- Local AI answers stream into the preview as they arrive. Cancel (Esc, ⌘R or a style key) stops the request at once.
- Optional shortcut per style in **Settings → Styles**: it opens the popup with that style already chosen.
- Replace now picks how to write for each app. Terminals (Terminal, iTerm2, Ghostty, WezTerm, kitty, Alacritty, Warp) offer Copy only, because a pasted newline can run a command. Slack, Discord, Notion and VS Code wait longer before the clipboard is restored.
- Popup accessibility: VoiceOver labels for the provider, styles, original text, rewrite and buttons, and announcements when a rewrite is ready or fails.
- Claude Code as a provider, verified for no-history use with Claude Code 2.1.66. Other versions are refused until they pass the check.
- Codex as a provider (not yet verified, so Retone refuses it for now). It runs with a private, temporary `CODEX_HOME`, so it does not use or change your `~/.codex`.
- For developers: `scripts/cli-history-check.sh` checks that a CLI version (Pi, OpenCode, Claude Code, Codex) writes no history before it is marked verified.
- All UI text now comes from an English catalog (`locales/app/en.json`), ready for translations.

Not tested yet in this release: Replace with the AX set strategy in Safari and Chrome (only reachable with the developer override `RETONE_APPLY_OVERRIDE`), and the popup with VoiceOver speech on. The accessibility tree was checked.

Still ad-hoc signed without automatic updates: grant Accessibility again after updating (System Settings → Privacy & Security → Accessibility: remove Retone, then add it again).

Update: `brew update && brew upgrade --cask retone`, or download the DMG below.

## Retone 0.1.0-beta.8 — 2026-11-22

- Fix: the selected text always wins. Retone reads the selection first (Accessibility, then ⌘C with the clipboard restored) and uses the clipboard only when nothing is selected. Clipboard text offers Copy only, never Replace.
- If an app reports a selection that Retone cannot read, Retone now shows an error instead of rewriting unrelated clipboard text.
- The popup says when it used the clipboard, and why: nothing was selected, or Accessibility is off.
- Hint: if Retone keeps using the clipboard although text is selected, the Accessibility grant is stale after an update. The switch can show on but not work. Remove Retone in System Settings → Privacy & Security → Accessibility, add it again, then open Retone again.

Still ad-hoc signed without automatic updates: grant Accessibility again after updating (System Settings → Privacy & Security → Accessibility: remove Retone, then add it again).

Update: `brew update && brew upgrade --cask retone`, or download the DMG below.

## Retone 0.1.0-beta.7 — 2026-11-22

- Fix: in Settings, the window's close, minimize and zoom buttons no longer cover the first sidebar item. The sidebar now starts below them.
- The Retone logo and name now head the Settings sidebar.

Still ad-hoc signed without automatic updates: grant Accessibility again after updating (System Settings → Privacy & Security → Accessibility: remove Retone, then add it again).

Update: `brew update && brew upgrade --cask retone`, or download the DMG below.

## Retone 0.1.0-beta.6 — 2026-11-21

- New Settings design: a sidebar with General, Provider, Styles and Privacy. Each page is one card of rows with an icon, a short help line and the control on the right, with rarely used settings under **Advanced**. The sidebar footer shows **What's new**, the version, and how this copy updates.
- **Launch at login** switch in **Settings → General**. macOS keeps this setting (System Settings → General → Login Items).
- Accessibility status and **Open Settings** are now in **Settings → General** (the Permissions page is gone).
- Address and Custom style open their own page; provider, default style and theme are dropdowns.
- Rune UI update.

Still ad-hoc signed without automatic updates: grant Accessibility again after updating (System Settings → Privacy & Security → Accessibility: remove Retone, then add it again).

Update: `brew update && brew upgrade --cask retone`, or download the DMG below.

## Retone 0.1.0-beta.5 — 2026-11-21

- Fix: Replace works in Slack and other Chromium and Electron apps. They report no focused field while the Retone popup is open, so Retone now reads the captured field again. It replaces only when that field still has focus and still holds the same selection.
- Local AI on your LAN or Tailscale: turn on **Settings → Provider → Allow LAN and Tailscale servers** (off by default). Retone accepts private addresses only, checks them when it connects, and asks for consent again for each new host.
- HTTPS for Local AI, with the macOS trust store.
- llama.cpp: a `llama-server` preset (`127.0.0.1:8080`), and an optional API key (`--api-key`), kept in the macOS Keychain. The Llama menu-bar app works through its address, for example `http://100.102.105.7:9931/v1`.
- New style prompts: each style has its own rules and an example, so Clear, Concise, Professional and Technical now give clearly different rewrites, with no invented greetings, sign-offs or details.
- For developers: `retone --eval-styles` runs sample texts through every style and checks the results.
- Use a local model of 3B or larger (for example `qwen2.5:3b`). Smaller models often ignore the style.

Still ad-hoc signed without automatic updates: grant Accessibility again after updating (System Settings → Privacy & Security → Accessibility: remove Retone, then add it again).

Update: `brew update && brew upgrade --cask retone`, or download the DMG below.

## Retone 0.1.0-beta.4 — 2026-11-21

- Fix: Replace was refused in every app with "another app is in front". The check before the paste asked macOS for the focused app while the Retone popup had focus. It now checks the field in the target app, and the live frontmost-app check is the last check before ⌘V.

Still ad-hoc signed without automatic updates: grant Accessibility again after updating (System Settings → Privacy & Security → Accessibility: remove Retone, then add it again).

Update: `brew update && brew upgrade --cask retone`, or download the DMG below.

## Retone 0.1.0-beta.3 — 2026-11-21

The v0.1.0-beta.2 tag failed to build and was never published, so this release carries its changes.

- App icon, menu-bar icon and logo (the rewrite loop with a text cursor), also used as the DMG volume icon.
- Switch provider and model from the popup: press ⌘P or click the provider label. Retone keeps the choice and asks for consent first for a new provider and model.
- Fix: after a failed Replace, Retry or a style change no longer offers Replace again (it could insert the text twice).
- Fix: the release build mounts its DMG at an explicit mount point (beta.2 failed there).
- Homebrew: the cask uses `depends_on macos: :sonoma`; install needs `brew trust --cask jellydn/retone/retone`.

Still ad-hoc signed without automatic updates: grant Accessibility again after updating. See the README for known limits.

Install (run `brew update` first): `brew tap jellydn/retone https://github.com/jellydn/retone && brew trust --cask jellydn/retone/retone && brew install --cask retone`, or download the DMG below.

## Retone 0.1.0-beta.1 — 2026-11-21

First beta. Retone rewrites the selected text in any app with your own hotkey.

- Popup at the caret (mouse pointer fallback) with a preview before anything changes.
- Styles: Clear, Concise, Professional, Technical, and a custom instruction.
- Providers: local OpenAI-compatible servers on loopback, Pi and OpenCode, with no-history safeguards.
- Safe replace: same app, field and selection only; nothing changes on failure or cancel; the clipboard is restored.
- Clipboard mode when Accessibility is not granted.
- Settings: shortcut recorder, provider, style, theme, privacy, permissions, updates.

Known limits: ad-hoc signed (Gatekeeper warning; Accessibility must be granted again after each update), no automatic updates in this build, tested on macOS 27.2 on Apple Silicon and in few apps. See the README.

Install (run `brew update` first): `brew tap jellydn/retone https://github.com/jellydn/retone && brew trust --cask jellydn/retone/retone && brew install --cask retone`, or download the DMG below.
