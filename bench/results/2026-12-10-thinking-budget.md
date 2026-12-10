# Model bench, 2026-12-10-thinking-budget

Apple M1 Max, 32 GB. Every style on every sample of
`retone --eval-styles`, 3 runs per model, through
`http://127.0.0.1:9931/v1`. Times are medians per rewrite.

| Model | Runs | Pass | Failed | Invented | Dropped | Concise | Expand | First token | Total (p90) | RAM | File |
|---|---|---|---|---|---|---|---|---|---|---|---|
| ggml-org/gpt-oss-20b-GGUF:MXFP4 | 3 | 91% | 0% | 3% | 1% | 74% | 160% | 0.55 s | 1.93 s (5.46 s) | 11.4 GB | 12.1 GB |
| LiquidAI/LFM2.5-2.6B-GGUF:Q4_K_M | 3 | 75% | 9% | 2% | 0% | 69% | 179% | 0.39 s | 0.86 s (2.48 s) | 2 GB | 1.7 GB |

Pass: answers that met every check of their style. Failed: requests with no answer, mostly the 60 s limit.
Invented: answers with a number the text does not have, or a detail copied from the prompt's example.
Dropped: answers that lost a number of the text (Summarize and TL;DR are not counted). Concise and Expand: median length
against the text (targets: at most 70%, and 120% to 200%). A model slower than 5 s per rewrite gets 1 run only.

## Top 3

