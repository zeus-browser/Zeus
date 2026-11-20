# Zeus Work native diagnostic — real Groq Free API QA (2026-11-20)

## Scope / owner authority

- Owner explicitly authorized this Desktop/Computer Use session. Only the
  isolated `Zeus Native QA` executable, Windows-native diagnostic dialogs,
  and localhost fixture `http://127.0.0.1:18718/` were operated.
- A Groq **GPT-OSS 120B**, medium-reasoning model was already selected in the
  isolated QA profile. The API key was **not read, printed, exported, changed
  or pasted into any tool**. No mock model server was run this time.
- Start: clean `feat/zeus-ui-first-fullframe` at `0e47398`. Test fixture
  initially HTTP 200; previous isolated executable rebuilt after source
  changes. Google/YouTube login and all personal tabs remained untouched.

## Real findings, in order

1. An already-open older Work canvas initially disabled **Send** and
   **New Work**. Source indicates these controls share
   `WorkEnvironmentSession.pending/loading` gates, but their actual
   internal state was **not instrumented**. Closing and relaunching only the
   isolated QA app restored a clean Work composer and permitted Send.
   Therefore *restart is an observed recovery, not a root-cause fix*.
2. The first actual Groq GPT-OSS 120B Work request was rejected with the
   UI message `1回のリクエストが、モデルプロバイダのプランで1分あたりに許可される量を超えています`.
   It did **not** reach the native tool dialog. Groq's official Free
   model limit for `openai/gpt-oss-120b` is **8,000 tokens per minute**
   (source: `https://console.groq.com/docs/rate-limits`,
   checked 2026-11-20). The existing Work Lead sets
   `LEAD_TURN_OUTPUT=8000`, already at that limit before counting a
   potentially substantial system prompt, tool schemas or user request.
   This is a structurally over-budget request, not an unavailable model.
3. Implemented an **isolated QA-only focused-tool request policy**:
   - `WorkLeadService::with_focused_tool(tool_name, output_cap)` is
     attached by the native Windows QA embedding only, alongside its
     existing `with_tool_set` registration. It activates only when the
     user's actual request explicitly names the available trusted native
     diagnostic tool. Other Work requests are unchanged.
   - The focused request offers only `zeus_diagnose_selected_page` and
     `finish`, uses a brief diagnostic system instruction and only the
     user's objective as its model input, omits unrelated Work skills and
     personal memory, and caps output to **1,024 tokens**. The platform
     still controls native authorization; provider/model cannot bypass
     the independent OS consent.
   - Source files:
     `crates/zephium-app/src/work_lead/mod.rs`,
     `crates/zephium-app/src/work_lead/lead.rs`,
     `desktop/src/work_lead_run.rs`.
   - `cargo check -p zephium-desktop --features zeus-native-qa --locked`
     **PASS** under Windows MSVC. Full
     `scripts/zeus/build-native-adblock-qa.ps1` **PASS**:
     Vite main 16,808 modules, onboarding Vite, Cargo debug QA executable.
4. **First real provider E2E:** A fresh Work request explicitly naming
   `zeus_diagnose_selected_page` was sent to *real Groq GPT-OSS 120B*
   without the earlier provider limit refusal. The AI independently
   returned a native tool call; the actual Windows
   `Zeus — AIページ診断の許可` modal appeared. A resulting Work canvas
   reply reported DOM nodes **180** and warning/error/network failure
   events **0**. Thus real provider -> Work tool -> native observation
   -> model response reached the user-visible canvas, not just a mocked
   protocol. **Owner-confirmed chronology (2026-11-20): the first
   native permission was approved BEFORE the successful Groq result.**
   This is a positive, user-approved real generative-model E2E PASS.
5. **Second real provider E2E (repeatability):** Restarted the localhost
   synthetic console/network event generator from Browse. The real Groq
   model again called the same native tool and the separate OS consent
   dialog appeared. Work returned `ページ診断結果: データなし`.
   **Owner-confirmed chronology: this response appeared BEFORE the later
   approval click.** Thus this cannot be counted as an approved-then-failed
   native diagnostic; it is a missed-consent timing case. No diagnostic
   counts were disclosed by this attempt.
6. On switching back to Browse, the synthetic generator was still
   running at **83/180** ticks despite substantially more than its
   nominal 41.5 seconds having elapsed. This is consistent with
   background page timer throttling; the exact schedule inside the
   native 1.8-second window is unproven. A 0-event result does not prove
   the site healthy. The first AI reply nonetheless said the page was
   behaving normally; **overconfident AI interpretation is another
   acceptance defect**, not a true healthy-page conclusion.
7. Stopped the fixture via its `検証イベントを停止` button; native
   UI confirmed `停止中`. The isolated QA app remains open in Browse
   with test model settings untouched. No external mock process was
   started. No personal browsing, login or API key disclosure.

## Verified / not verified

| Requirement | Status |
| --- | --- |
| Real GPT-OSS 120B API usable from isolated Zeus Work | PASS |
| Previously over-budget free request mitigated for focused QA diagnosis | PASS |
| Real model calls `zeus_diagnose_selected_page` in Work | PASS (twice) |
| Real OS consent modal presented on real model call | PASS (twice) |
| Real model returns a structured Work answer with numeric DOM result after actual approval | PASS (first run, owner confirmed) |
| Repeatable approved nonzero console+network report | NOT_TESTED (second approval occurred too late) |
| Correct model caveat for missing/zero events | **NOT PASS** |
| Repeatable cancellation, tab-switch/profile-switch/navigation races | NOT_TESTED |
| Normal production Work with no QA flag | Source path unaffected; no new physical regression performed |
| Full Native Developer Agent and external MCP adapters | NOT COMPLETE |

## Next engineering gates (not extra user-facing UI)

Instrument only native diagnostic **phase/reason codes** in local QA (no
URLs, raw CDP, model prompts or credentials) to distinguish
`consent_callback_no`, `focus_or_run_cancelled`,
`document_reattest_rejected`, `sample_unavailable`,
`empty_sample` and `model_finish_failed`. Reproduce the repeated
approval miss and repair its actual root cause, with minimal targeted
regressions. Test a generator whose background timing is independently
verifiable, rather than equating an interval-driven 90s loop with
guaranteed events during 1.8s. Ensure the model states *no errors were
observed in the sample*, not *the page is healthy*. Only then qualify
the native real-provider diagnostic for reliable use; do not enable
Codex/ChatGPT MCP adapters yet.
