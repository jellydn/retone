# Retone guide

Details that the [README](../README.md) leaves out: the right-click menu, Settings, providers, local models and the no-history rules.

## Right-click menu (macOS Services)

You can use Retone without a hotkey:

1. Select text in an app that supports Services, for example Safari, Chrome, Mail, Notes or TextEdit.
2. Right-click the selection and choose **Retone: Fix Spelling and Grammar**, **Retone: Improve Writing**, **Retone: Summarize**, **Retone: Bullet Points** or **Retone: TL;DR**. When the menu has many items, macOS puts them under **Services ›**. You can also use the app menu: **App name › Services**.
3. The popup opens with a preview in that style. You can change to a different style with a number key, or with **6 More**.
4. For Summarize and TL;DR, **Enter** copies the result and **⌘Enter** replaces the selection. For the other styles, **Enter** replaces.

**TL;DR** is useful for long text, for example an article in Safari. When the text has about 150 words or more, you get a `TL;DR` line (with the text's own title, if it has one), the main point, key takeaways and one closing line. For a shorter text, you get only the main point in one sentence.

To turn the items off, turn off **Settings → General → Right-click menu (macOS Services)**. Retone then ignores them. macOS does not let an app hide its own Services items, so to remove them from the menu, click **Open Keyboard Settings**, then **Keyboard Shortcuts › Services › Text**, and turn off the Retone items.

If the items do not show:

- Turn them on in **System Settings → Keyboard → Keyboard Shortcuts → Services → Text**.
- After you install or move Retone, macOS can need some time to update the menu. Log out and log in again, or run `/System/Library/CoreServices/pbs -update`.
- Many Electron apps (Slack, VS Code, Discord) do not show Services. Use your hotkey in these apps.
- Without Accessibility permission, the items still work, but the popup gives only Copy.

You can also give a Services item a keyboard shortcut in the same System Settings pane. See [TROUBLESHOOTING.md](../TROUBLESHOOTING.md) for more.

## Settings

Settings has a sidebar of pages. Each page is one card of rows, with rarely used settings under **Advanced**. The sidebar footer shows **What's new**, the version, and how this copy updates.

| Page     | What it does                                                                                                                               |
| -------- | ------------------------------------------------------------------------------------------------------------------------------------------ |
| General  | Record the global hotkey and test it, default style, theme, Accessibility status, **Launch at login** and the **Right-click menu** switch. |
| Provider | Choose Local AI, Pi, OpenCode, Claude Code or Codex. For Local AI: address (with presets), LAN and Tailscale switch, API key and model.    |
| Styles   | Default style, your custom instruction, and an optional shortcut per style.                                                                |
| Privacy  | The no-history rules, **Revoke all** consent, and turning an adapter on again after the guard.                                             |

## Providers and the no-history rules

Retone asks for consent the first time it sends text to a provider and model, and saves that consent per provider and model. A Local AI server outside this Mac also gets its own consent per host.

| Provider    | How Retone runs it                                                                                                                                                                                                                                                                                                                                                               |
| ----------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Local AI    | HTTP or HTTPS to an OpenAI-compatible `/v1/chat/completions`, streamed into the preview (Copy and Replace wait for the end). Presets for Ollama (`127.0.0.1:11434`), LM Studio (`127.0.0.1:1234`), llama.cpp (`127.0.0.1:8080`) and Llama.app (`127.0.0.1:9931`). Optional API key in the Keychain. See [Local AI on your LAN or Tailscale](#local-ai-on-your-lan-or-tailscale). |
| Pi          | `pi -p --no-session` with tools, extensions and context files off, and `--thinking off` with the text on stdin, in a private temporary folder. Tested with Pi 1.5.2, 1.6.0, 1.6.1, 1.7.0 and 1.9.1. A newer version is checked on its first use, after you press **Check this version**.                                                                                                |
| OpenCode    | `opencode run` with an in-memory database, auto-update off, and data folders in a private temporary folder that Retone deletes after the run. Tested with OpenCode 2.3.0. A newer version is checked on its first use, after you press **Check this version**.                                                                                                                                                                                                        |
| Claude Code | `claude -p --no-session-persistence` with tools, MCP servers, hooks and skills off, and prompt history and auto memory skipped. Your user settings stay loaded for the API address and login. Tested with Claude Code 2.1.66. A newer version is checked on its first use, after you press **Check this version**. The check cannot read a login saved in the Keychain; a token in `settings.json` works.                                                                                                                                                                    |
| Codex       | `codex exec --ephemeral` in a read-only sandbox, without your `config.toml`, with the shell, memories, plugins and browser off. Codex keeps its state in a private temporary folder that Retone deletes after the run; only your `auth.json` is copied in. **Not verified yet**: the first-use check fails for Codex 0.172.0, because Codex saves SQLite databases that can hold prompts, so Retone does not use it unless you press **Use anyway**.                                            |

**Clipboard managers:** Retone reads the selection through Accessibility first. When an app does not offer it, Retone asks the app to copy it (⌘C), then puts your clipboard back. The app writes that copy, not Retone, so Retone cannot mark it as transient, and a clipboard manager can save it in its history. Retone's own paste for Replace is marked transient, so clipboard managers skip it. To keep such text out of a clipboard manager's history, pause the manager or exclude the app in it.

## Rules for every CLI provider

- Retone checks the CLI version. A version that is not verified is checked once, on its first rewrite after you press **Check this version**: Retone keeps the answer and remembers the version only if the CLI saved nothing apart from a short list of start-up files that hold no text (such as an install ID), all in a private folder that Retone deletes afterwards. A version that failed the check is refused until you press **Use anyway** for it: the CLI can then keep the files it saves, which can hold your text, and the guard below does not turn it off ([ADR 0013](adr/0013-use-a-failed-cli-version-after-acknowledgement.md)). A version that Retone cannot read is refused. Settings → Privacy lists the checked versions, with **Check again**, which also undoes **Use anyway**.
- The text goes on stdin, never in arguments, so other processes cannot read it from the process list.
- Each run uses a `0700` temporary folder that Retone deletes afterwards.
- A guard compares the CLI's own data folders before and after each run (Pi: `~/.pi/agent/sessions`; OpenCode: its `~/.local/share`, `~/.local/state`, `~/.cache` and `~/.config` folders; Claude Code: `~/.claude/projects`; Codex: `~/.codex/sessions` and `~/.codex/memories`). When one changes, Retone turns that adapter off and names the folder. Other locations are not watched.
- A run that takes too long is stopped with its whole process group.
- Your provider still sees the text. For OpenCode with a hosted model, that model's provider sees it too.

## Choosing a local model

Use a 3B model or larger. Smaller models often gave almost the same text for every style, did not shorten text for Concise, and dropped facts. LFM3 Omni 2B passed 94% of the checks, but its Clear answer changed who did the work ("I fixed" became "you fixed"). Retone asks the server not to think before it answers (`reasoning_effort: "none"`). With that, Qwen3.5 4B, Granite 4.2 3B and Gemma 4 answer in about 1 s; before, they took 5 to 50 s. LFM2.5 2.6B and gpt-oss-20b ignore `reasoning_effort`, so Retone also sends `thinking_budget_tokens: 0` ([results](../bench/results/2026-12-10-thinking-budget.md)). That cut gpt-oss-20b from 6.4 s to 1.9 s per rewrite, and it passed 91% of the checks, up from 86%; Concise still often stayed too long. It cut LFM2.5 2.6B from 5.9 s to 0.9 s, but without thinking it passed only 75% of the checks, down from 89%, and 9% of its answers ran on far past the text.

`scripts/model-bench.sh` ran every style on four sample texts, three times, with 21 models on an Apple M1 Max ([results](../bench/results/2026-11-27-thinking-off.md), [how to run it again](../bench/README.md)). The top 3, also under **Settings → Provider → Recommended models**:

| Pick         | Model                 | File   | Time per rewrite | Pass | Ollama                                              | Llama.app and llama-server                    |
| ------------ | --------------------- | ------ | ---------------- | ---- | --------------------------------------------------- | --------------------------------------------- |
| Fastest      | Qwen2.5 3B Instruct   | 2.1 GB | 0.6 s            | 92%  | `hf.co/Qwen/Qwen2.5-3B-Instruct-GGUF:Q4_K_M`        | `Qwen/Qwen2.5-3B-Instruct-GGUF:Q4_K_M`        |
| Smallest     | Llama 3.2 3B Instruct | 2.0 GB | 0.7 s            | 90%  | `hf.co/bartowski/Llama-3.2-3B-Instruct-GGUF:Q4_K_M` | `bartowski/Llama-3.2-3B-Instruct-GGUF:Q4_K_M` |
| Best quality | Qwen2.5 7B Instruct   | 4.7 GB | 1.2 s            | 99%  | `hf.co/Qwen/Qwen2.5-7B-Instruct-GGUF:Q4_K_M`        | `Qwen/Qwen2.5-7B-Instruct-GGUF:Q4_K_M`        |

LM Studio: search for the Hugging Face name, download the Q4_K_M file, then choose the model with **List**.

### Recommended local models by memory

A Mac with more memory can run a larger model. We tested five models from [Llama.app's list](https://llama.app/models) on an Apple M1 Max with 32 GB (December 2026). Each model rewrote three sample texts (a chat message, an email and meeting notes) with Retone's Clear, Fix and Professional prompts, three times, through Llama.app's server. Times are medians per rewrite. Memory is the peak of the server process that holds the model.

| Pick for      | Model (Llama.app ID)                                               | First token | Speed    | Time per rewrite | Memory  | Quality                                                                                                                                                                                                      |
| ------------- | ------------------------------------------------------------------ | ----------- | -------- | ---------------- | ------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| **16 GB Mac** | Gemma 4 E4B (`ggml-org/gemma-4-E4B-it-GGUF:Q4_0`)                  | 0.12 s      | 62 tok/s | 1.0 s            | 5.6 GB  | Good. Fix leaves correct text alone; Clear and Professional keep every number and the paragraph form. Clear dropped an "I think" and made "something came up" urgent.                                        |
|               | Gemma 4 12B (`ggml-org/gemma-4-12B-it-GGUF:Q4_0`)                  | 0.41 s      | 36 tok/s | 1.9 s            | 10.4 GB | Good, and the most exact Fix. Professional made the notes a list and cut the greeting. Slower than E4B for no clear gain.                                                                                    |
|               | Ministral 3 8B (`ggml-org/Ministral-3-8B-Instruct-2512-GGUF:Q8_0`) | 0.21 s      | 36 tok/s | 1.8 s            | 9.8 GB  | Weak. Made the notes a bold Markdown list, dropped a name, and added sentences the writer did not write.                                                                                                     |
| **32 GB Mac** | Gemma 4 26B-A4B (`ggml-org/gemma-4-26B-A4B-it-GGUF:Q4_0`)          | 0.22 s      | 72 tok/s | 0.9 s            | 15.7 GB | Best Fix (keeps "2" and "10am" as written), fastest rewrite. Clear and Professional made the notes a list.                                                                                                   |
|               | LFM 2.5 24B-A2B (`ggml-org/LFM2.5-24B-A2B-GGUF:Q4_K_M`)            | 0.40 s      | 90 tok/s | 1.2 s            | 13.5 GB | Weak. Clear changed little, and Professional added "Kind regards, [Sender]". It ignores `reasoning_effort: "none"`, so Retone also sends `thinking_budget_tokens: 0`; without it, LFM thought for 6 to 18 s. |

- **16 GB Mac: Gemma 4 E4B.** It has the fastest first token, uses the least memory, and wrote as well as Gemma 4 12B.
- **32 GB Mac: Gemma 4 26B-A4B.** It has the fastest rewrite and the most exact Fix. If you rewrite paragraphs that must stay paragraphs, Gemma 4 E4B is also a good choice here.
- **Serving another Mac over LAN or Tailscale while large apps run: Gemma 4 E4B.** A virtual machine, a container or a browser can leave about 2 GB free for the model. Gemma 4 26B-A4B then sent a few tokens per minute and reached the 60 s limit, while Gemma 4 E4B answered a Tailscale request in 3.9 s from a cold load (first token 3.5 s) and 0.3 s when loaded.
- LFM 2.5 24B-A2B is fast, but it wrote worse than Gemma 4.

Every answer of the three Gemma models and Ministral 3 8B passed Retone's checks for Clear, Fix and Professional (`retone --eval-styles --style ID`), with no invented details. The first rewrite after you change the style can take up to 1 s longer, because the server reads the new prompt. The first rewrite with a model also waits while Llama.app loads it: 5 s for Gemma 4 E4B, 11 s for Gemma 4 26B-A4B. Llama.app offers these Gemma models also as Q8_0; that file needs about twice the memory, so Gemma 4 26B-A4B Q8_0 does not fit 32 GB.

## Local AI on your LAN or Tailscale

By default, Retone sends text only to a server on this Mac (`127.0.0.1`, `localhost`, `::1`). To use a server on another machine, turn on **Settings → Provider → Allow LAN and Tailscale servers**, then enter its address, for example `http://192.168.1.20:11434/v1`, `http://100.101.1.2:11434/v1` or `https://box.tailnet.ts.net/v1`.

- Retone accepts private addresses only: `10/8`, `172.16/12`, `192.168/16`, `169.254/16`, Tailscale's `100.64/10`, and IPv6 `fc00::/7` and `fe80::/10`. Host names are allowed when every address they resolve to is private. Retone checks the addresses at connect time, uses no proxy and follows no redirects, so the text cannot go to a public address.
- Plain `http://` is not encrypted on your network. Tailscale encrypts the traffic for you; on a shared LAN, use `https://`. HTTPS uses the macOS trust store, so a certificate from your own CA works after you trust it in Keychain Access.
- The server must listen beyond loopback: for Ollama, set `OLLAMA_HOST=0.0.0.0`; in LM Studio, turn on **Serve on Local Network**.
- Retone asks for consent again for each new host.

### llama.cpp (`llama-server`)

```sh
llama-server -m ~/models/qwen2.5-3b-instruct-q4_k_m.gguf --host 0.0.0.0 --port 8080 --api-key "$(openssl rand -hex 16)"
```

- Choose the **llama.cpp** preset (or your server's LAN or Tailscale address), then **List** in the **Model** row. llama-server serves one model and reports its file path as the ID; Retone shows only the file name. Add `--alias qwen2.5-3b` for a shorter name.
- With `--api-key`, paste the key in **API key** and click **Save**. Retone keeps it in the macOS Keychain (not in its settings file) and sends it as `Authorization: Bearer …`. Without the key, Retone says that the server needs one.
- Use `--host 0.0.0.0` only together with `--api-key` or on Tailscale: without a key, anyone on your network can use the server.

### Llama.app

[Llama.app](https://llama.app) is a menu-bar app from the llama.cpp team. It serves an OpenAI-compatible API at `localhost:9931/v1`, with no API key.

- Install a model in Llama.app, then choose the **Llama.app** preset and **List** in the **Model** row. Llama.app lists every installed model, such as `Qwen/Qwen2.5-3B-Instruct-GGUF:Q4_K_M`, and loads the one Retone asks for. The first rewrite with a model waits while Llama.app loads it, and the popup shows **Waiting for the model to load…** after 5 s.
- Llama.app unloads a model after 5 minutes without use, and loads it again on the next rewrite. If Homebrew upgrades `llama.cpp` while Llama.app runs, Llama.app cannot start a model again until you quit and reopen it: the request waits and the model stays "unloaded". After 15 s, Retone stops the rewrite and tells you to restart the server. Quit and reopen Llama.app after each `brew upgrade` that updates `llama.cpp`.
- A Mac that is low on memory loads and runs a model slowly. If rewrites stop part way or reach the 60 s limit, close large apps or virtual machines on the Mac that runs Llama.app, or choose a smaller model.
