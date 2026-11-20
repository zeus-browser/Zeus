# Zeus Native Developer Agent — first real Work model tool (QA only)

**2026-11-20 | Source milestone: compiled Windows QA; physical model-tool
acceptance is NOT_TESTED.** The earlier successful CDP diagnosis and failed
network event sampling were **local Work UI** tests, not proof of an AI
model's independently consented diagnostic tool.

## Product goal / non-negotiable boundary

Keep the existing Zeus/Zephium Work model runtime, plan/admission path and
native browser. A user may ask the Work AI to diagnose the selected ordinary
page. The **model requests** a fixed tool, but cannot authorize its own
observation or name a browser tab. Zeus Rust resolves the trusted selected
tab, checks the active Work run's profile, displays a **single native OS
dialog explicitly describing numeric measurements being sent to the user's
selected AI model**, re-attests the same committed document and then samples
for 1.8 seconds.

The existing `このページを診断` local UI remains unchanged: its native
consent still promises **no AI sharing**, and it never auto-forwards local
reports. Model-oriented diagnosis takes a **separate native consent path**.
This is safety in native implementation, not new multi-step QA user-facing
controls.

## Actual implementation

1. `crates/zephium-app/src/work_lead/mod.rs`: host-only
   `WorkLeadService::with_tool_set` injects a trusted `LeadToolSet`
   alongside the usual registered Work tools. No new autonomous model
   runtime or external port is created. Desktop attaches the tool only
   under `windows + zeus-native-qa` through
   `desktop/src/work_provider.rs` and `work_lead_run.rs`.
2. `desktop/src/zeus_model_diagnostics.rs`: fixed model-visible tool
   `zeus_diagnose_selected_page` is offered only to the existing Work
   lead. It takes **no arguments**, rejecting any injected selectors.
   Each recently tracked Work attempt may trigger at most one native
   consent dialog, preventing repeated surprise prompts after denial.
   The QA-only in-memory replay fence retains the most recent 64
   attempt IDs; an old attempt is not an authorization capability.
3. Before the dialog, native code requires Zeus main chrome in focus,
   Work enabled, an unretired native Observe owner, a verified selected
   regular Browse document and **profile equality with the admitted Work
   run**. The real OS dialog explicitly says the selected AI model will
   receive only DOM-node / Console severity / Network event **counts**,
   not page text, URL, cookies, password, headers, bodies or arbitrary CDP.
4. On approval, main chrome is refocused and the **identical document**
   must be re-attested. The original native Work-owned Observe authority,
   WebView2 1.8-second sampler, post-sample scope check and native stop
   are reused. Denial, loss of focus/authority, Work cancellation, invalid
   measurements and timeouts return only fixed error text to the model.
5. `model_counts` explicitly recognizes only the existing safe numerical
   fact categories. The result is bounded JSON with fixed field names
   and source/caveat strings, optional u16 counts (null means unmeasured),
   no page-derived strings or IDs. Unknown categories, duplicates, counts
   above 1024, empty or truncated reports **fail closed**.
6. Tool completion revokes the **exact Observe receipt** through
   `WorkObserveOwner::stop_if_matching`, including cancellation/timeout.
   A stale model-tool future cannot cancel a later native diagnostic.
   Work's current source-driven global Stop/owner-disable hooks continue
   to revoke current authority. This does not authorize navigation,
   DOM scripting, file access or other Control scope.

## Test evidence / qualification

- Windows QA desktop `cargo check -p zephium-desktop --features
  zeus-native-qa --locked`: PASS for the initial implementation;
  rechecked on final source revision below.
- Normal (without `zeus-native-qa`) Windows desktop
  `cargo check -p zephium-desktop --locked`: **PASS**, using the
  ordinary feature set. This is a compilation check, not a packaged
  production-browser behavioral test.
- `cargo test -p zephium-desktop --lib --features zeus-native-qa
  --locked zeus_model_diagnostics::tests::`: **3/3 PASS** for one native
  modal per attempt, strictly sanitized numeric JSON, missing measurements,
  unexpected categories, duplicate fields and invalid counts.
- `cargo test -p zephium-desktop --lib --features zeus-native-qa
  --locked zeus_work_observe::tests::stale_model_tool_teardown`:
  **1/1 PASS**, confirming old tool teardown cannot revoke a new grant
  with the same deadline. These use a library-only test executable and
  do not overwrite the running isolated QA browser.
- Rustfmt and `git diff --check`: PASS.
- StackMarshal bounded Run `20261120-053923-bc002360` did not advance
  beyond `INVOCATION_CHECK`, and was honestly stopped with actual
  `CHECKPOINT_READY` files. Direct MCP performed the implementation
  and tests; do not call the orchestration Run `COMPLETE`.
- An isolated QA test build and tests are required to qualify these
  changes. The existing live isolated QA executable was **not rebuilt
  or operated in this continuation**, and no model provider was contacted
  as an acceptance test.

### Remaining release / acceptance gates

**DO NOT call the model tool physically qualified or the Developer Agent
complete** until an owner-authorized Computer Use session tests a real
Work AI request on the localhost fixture, verifies the exact native
`Zeus — AIページ診断の許可` dialog and denial, confirms **no page
facts reach the model before consent**, then verifies a fresh approval
returns accurate nonzero counts through the real model tool without
unnecessary UI. Test focus/tab/profile switches, Work cancellation,
navigation, stale receipt/race, crash, process restart and debugger
coexistence; also measure Work latency.

Developer Agent still needs correlated redacted DOM/Console/Network evidence,
explicitly authorized Control scope and production acceptance. Codex and
ChatGPT MCP adapters remain deferred until this shared native capability
is qualified; Google/YouTube login remains owner-DEFERRED.

## 2026-11-20 16:29–17:18 JST — owner-authorized physical Work-tool QA

**Narrow acceptance: PASS for a scripted provider's real tool-call path;
NOT_TESTED for a genuine generative model/provider.** The owner explicitly
approved this Computer Use session. Only the isolated
`%TEMP%\zeus-cargo-ascii-target\debug\zephium-desktop.exe` QA
window, its native OS consent dialogs, and the loopback fixture were
operated; neither Chrome/personal tabs nor credentials were touched.

### Environment and original blocker

- Rebuilt exact source `a8cd4f5` using
  `scripts/zeus/build-native-adblock-qa.ps1` (main Vite,
  onboarding Vite, Windows MSVC binary **PASS**). The earlier executable
  lacked the Work lead tool; reusing that old binary would be invalid QA.
- The first real Work request returned
  `モデルまたはブラウザが現在利用できません。` **before a model
  invocation**. Isolated QA profile's Settings → Models had no usable
  model/API key, and no Ollama/LM Studio local inference service was
  listening on its usual loopback ports. This is an environment blocker
  to a real generative-provider E2E, **not** evidence of a broken native
  diagnostic implementation. Never consume personal API keys without
  separate authorization.
- Retested the existing **local-only** `このページを診断` on
  `127.0.0.1:18718`: OS native consent, report and scope remained
  functional (warnings **2**, errors **4**, requests **4**, failed or
  cancelled **2** in a 1.8-second sample). The local-only result
  explicitly remained **not disclosed to the model**.

### Real model protocol, simulated responses

Added reproducible QA harness `scripts/zeus/serve-developer-agent-model-qa.mjs`,
which binds to **127.0.0.1:18818 only** and simulates an OpenAI-compatible
`GET /v1/models` / streaming `POST /v1/chat/completions` endpoint with
model ID `zeus-qa-scripted-not-ai`. It is **NOT a generative AI model**:
it deterministically returns a single
`zeus_diagnose_selected_page({})` tool call, reads the subsequent
`role: tool` response and submits a fixed `finish` reply to Work.
Only aggregate event counters are available via loopback `GET /health`;
the harness never persists or prints requests, prompts or tool payloads.
Its syntax passed `node --check`. This requires no external API key,
network call or extra browser/AI service and changes no production Rust.

1. **Work→model→native tool→OS modal — PASS.** Set the isolated QA
   profile's custom compatible endpoint to
   `http://127.0.0.1:18818/v1` (blank API key), then asked the actual
   Zeus Work composer to use the diagnostic tool. Loopback health
   confirmed the model request offered the tool. A real Windows
   `Zeus — AIページ診断の許可` dialog appeared, accurately stating
   that event counts would be sent to the selected AI model, possibly an
   external service, while excluding URL/page bodies/credentials.
2. **Native refusal and no report egress — PASS (narrow).** Selected
   `やめる` rather than Approve. The harness saw **0 sanitized
   diagnostic results** in the subsequent requests; it was not possible
   for this refusal to deliver numeric page counts to the simulated
   provider. The very first mock lacked a `finish` response and Work
   consequently rendered its normal incomplete-run fallback: this
   initial unfinished canvas was a **fixture limitation**, not a
   model-result leak. The mock was later extended to issue Work's own
   `finish` tool and was restarted from a clean counter state.
3. **Approved native result and Work UI — PASS.** Submitted a fresh
   Work request, selected `診断と共有を許可` in the *real* native
   dialog, and observed native redacted numeric JSON arrive as the
   next `role: tool` content at the simulated model endpoint and as a
   scripted Work reply. One first sample contained **0 measured events**
   after the 90s synthetic event generator had elapsed; this is not a
   positive collection sample but still verified the complete data path.
4. **Nonzero model-visible native sample — PASS.** Restarted the
   localhost page generator, submitted a new Work request, re-approved
   its distinct native model-sharing consent, and verified that the
   actual Work canvas displayed the scripted report:
   **warnings=2, errors=4, started=4, interrupted=2**. These match
   the local CDP QA event counts. The running scripted model's
   `/health` showed `requests=4, tool_offers=4, tool_results=2,
   tool_error_results=0, finish_calls=2`. Its final reply explicitly
   said `This is NOT generative AI`. No personal pages were sampled.

### Cleanup, limits, next acceptance

- Stopped the localhost synthetic page generator and verified
  `停止中`. The QA app was left open in Browse. Removed the temporary
  custom compatible model endpoint from **only the isolated QA
  profile** (the settings UI again showed the unconfigured custom
  server). Verified the model QA helper's exact node process identity
  before stopping PID 44724; the mock server was confirmed exited.
- **This is now a physically qualified mock-provider Work-to-native
  diagnostic handshake**, not a validated real generative AI agent.
  The genuine AI integration is still blocked by lack of configured
  provider in the QA identity. With a separately authorized provider or
  a real local inference runtime, test autonomous model tool selection,
  real provider parsing, denial, permission, nonzero counts, and final
  answer; then test cancelled runs, modal focus, tab/profile/navigation
  and debugger races before production qualification. Do not enable the
  Codex/ChatGPT MCP adapters or claim the entire Developer Agent is
  complete on the basis of a scripted model.

- Scoped StackMarshal Run `20261120-073102-c7eacf6e` stayed at
  `INVOCATION_CHECK` with no task graph and was honestly stopped to
  `CHECKPOINT_READY`; the real build, Computer Use, synthetic model
  protocol and verification were conducted directly. Never report the
  StackMarshal Run as COMPLETE.
