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
