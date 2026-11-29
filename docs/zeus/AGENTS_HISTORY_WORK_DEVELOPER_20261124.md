# Work Developer Agent chronology

歴史記録・現在の許可ではない。過去の Desktop 許可は記録されたセッションに限る。

**2026-11-16 AI scope is tracked, not shipped:**
`docs/zeus/WORK_DEVELOPER_AGENT_PHASE0_20261116.md` documents the source
reuse audit; the user-facing Developer Agent has **no live Windows MVP PASS**.
`docs/zeus/WORK_DEVELOPER_OBSERVE_CONTRACT_20261116.md` defines a
Zeus QA-feature-gated pure Rust authorization contract and offline negative
tests. There is **no privileged UI consent, Work/provider connection,
tab observation, CDP adapter or diagnostic stream** in this contract.
`docs/zeus/WORK_DEVELOPER_EVIDENCE_CONTRACT_20261116.md` defines an
additional **typed no-secrets-by-construction metadata buffer** with a
fresh Observe authority check on append and delivery; no untrusted page
text, raw URLs or model/IPC access. Both are dormant QA source contracts.
`docs/zeus/WORK_DEVELOPER_WORK_OWNER_20261116.md` adds QA-only native Work
ownership and immediate stop on AI/Work disable, Work pane hide and desktop
shutdown. **Observe issuance is still test-only**: do not wire a model or
Svelte tab ID as an attested document, and do not claim native MVP PASS.
`docs/zeus/WORK_DEVELOPER_NATIVE_DOCUMENT_WITNESS_20261116.md` now defines
independent QA-only Shell scope and native WebView2 committed epoch witnesses.
  Neither is a user-gesture proof; they cannot issue grants or read pages.
  The QA Work owner now performs a **read-only join**, not an atomic grant.
  Never treat two separate successful queries as atomic authorization.
`docs/zeus/WORK_DEVELOPER_NATIVE_JOIN_20261116.md` adds a QA-only internal
Work preflight that rechecks Shell/engine identities and a Work Stop serial;
it **does not** issue Observe grants and is not wired to UI, an atomic
native document authorization or model submission. It cannot be used as
cached authorization.
`docs/zeus/WORK_DEVELOPER_EVENT_REVOCATION_20261116.md` now adds QA-only
engine/Shell event *cancellation* to the dormant Work preflight. Its events
are NOT native navigation-start-atomic; this is not a user gesture, scoped
live grant or approval to send page data to a model.
`docs/zeus/WORK_DEVELOPER_SCOPED_PREFLIGHT_20261117.md` further scopes the
**temporary** candidate to the Shell-selected tab/profile/space/window,
fail-closes before native selection and stops on real Windows focus loss.
It does NOT implement atomic navigation-begin, user consent or a live reader.
`docs/zeus/WORK_DEVELOPER_NAVIGATION_POLICY_FENCE_20261117.md` now marks
the **native committed document witness stale synchronously at Windows
WebView2/Wry main-frame navigation policy entry** (QA feature only), before
engine/Shell notification. This is an early source-of-truth witness fence,
NOT native atomic Observe grant/read authorization or a working AI agent.
`docs/zeus/WORK_DEVELOPER_QA_UI_PREFLIGHT_20261117.md` adds a Work-only,
QA-only **readiness check and native Stop** control with explicit
`ready_no_observation` status. Three Specta commands are inert on ordinary
builds. No runtime Observe grant, page read or model submission is enabled.
`docs/zeus/WORK_DEVELOPER_LOCAL_LEASE_20261117.md` adds a **30-second,
readless, native QA local authorization lease** with explicit Start,
status polling and Stop. Existing source-only no-start statements describe
earlier checkpoints; this lease is **not trusted human gesture proof** and
**never authorizes any page collector or model/provider delivery**. Regular
builds are inert. Do not report a working DOM/Console/Network Developer Agent.
`docs/zeus/WORK_DEVELOPER_NATIVE_CONSENT_RACE_20261117.md` adds a **QA-only
native OS confirmation** bound to the same pre- and post-dialog document,
and receipt-specific status validation so stale responses cannot revoke
new leases. This is a testable native consent path, **not** live Windows QA
or authorization for any DOM/Console/Network reader or model disclosure.
`docs/zeus/WORK_DEVELOPER_NATIVE_LEASE_EXPIRY_20261118.md` adds a
**receipt-checked native 30-second expiry task**, independent of UI polling.
It only retires stale local authorization and does not add page access.
**Owner 2026-11-19 external AI proposal:**
`docs/zeus/EXTERNAL_AI_PLUGIN_AND_BRANDING_20261119.md` specifies one shared
Rust Developer Diagnostics core with future adapters for Zeus Work, Codex
and ChatGPT MCP. **Later same-day native milestone:**
`docs/zeus/NATIVE_DEVELOPER_READER_20261119.md` adds a QA-only fixed CDP
DOM node count and a 1.8s browser Log/real Runtime Console+exception/Network
request and failed-or-cancelled event counter, native consent,
read-time identity joins, local Work report and Stop cancellation. Earlier
preflight documentation's "no reader" statement is historical. It is still
**not** full native Developer Agent functionality, physical QA or model tool
integration. No MCP listener exists yet. Do not confuse a source sample
with production-ready page diagnostics or approved provider disclosure;
remote MCP requires separate authentication, native authorization and
redacted egress. The same note defines the Zeus UI branding boundary:
native Zeus-owned labels should say Zeus, but do not relabel the upstream
hosted Zephium AI account as if Zeus operated it. Preserve attribution.
**2026-11-20 new QA-only Work model tool source milestone:** See
`docs/zeus/NATIVE_DEVELOPER_WORK_TOOL_20261120.md`. Work can register
the fixed native `zeus_diagnose_selected_page` model tool through
the existing lead tool registry (not a second runtime). It requires a
separate, explicit native OS dialog that says **numeric sanitized page
events will be shared with the selected AI model**. This is distinct
from the existing local-only page diagnostic consent, which still
**never shares with AI**. Source/compile success is NOT physical Work
model-call QA; keep external MCP adapters gated until verified.
**2026-11-20 owner-authorized desktop follow-up (later event):**
`docs/zeus/NATIVE_DEVELOPER_WORK_TOOL_20261120.md` now records a
real native Work tool-call/OS consent/nonzero numeric-result **PASS
through a deterministic localhost OpenAI-compatible model simulator**,
and refusal returning **no numeric report**. The isolated QA profile
had no configured genuine AI provider; the mock is **not** a real
generative-model E2E pass. Its temporary endpoint was removed and
its helper stopped after physical QA. Do not conflate protocol-path
qualification with full Developer Agent or real provider qualification.
**2026-11-20 real Groq Free API physical follow-up:** See
`docs/zeus/REAL_GROQ_FREE_API_QA_20261120.md`. Isolated QA on Groq
GPT-OSS 120B originally hit a single-request Free TPM plan limit
(Work Lead's 8K output reservation plus input); the new QA-only
explicit diagnostic-focused tool profile with 1024 output cap passed
Windows compile/build and actually called the trusted native diagnostic
via real Groq twice. **Owner confirmed the first native consent was
approved BEFORE the successful Groq reply (DOM nodes 180)**. The
second "no data" response preceded its late approval; it is not a
failed approved diagnostic. Zero events are NOT proof of a healthy page, and
repeated positive real-model samples are still unqualified. The old
Work pending-disabled composer required an isolated QA restart; its
root cause is not repaired. Keep MCP gated.
**2026-11-20 diagnostic-permission UX follow-up:** See
`docs/zeus/NATIVE_WORK_DIAGNOSTIC_PERMISSION_MODE_20261120.md`. The owner
requested a single Work settings choice between per-call native consent
and persistent automatic permission, instead of showing a Windows dialog
on every diagnostic. This is the *bounded numeric selected-tab diagnostic*
permission only: default ask, explicit always, native-only enforcement
with immediate downgrade revocation. It is not blanket browser/file/MCP
Control permission; future capabilities need separately scoped policy.

**2026-11-20 owner-approved isolated Desktop qualification:** a fresh
full Windows QA rebuild and actual localhost `127.0.0.1:18718` interaction
verified native Work→Browse through both the mode toggle and canonical top
tab, plus one-button native read-only diagnostics with positive/zero synthetic
events, repeated report, refusal and recovery. See
`docs/zeus/NATIVE_QA_DESKTOP_20261120.md` for precise scope/limits. This is
not product-wide Windows qualification. This explicit Desktop grant applied
to **that session only**; ask again before any future Desktop interaction.


## 2026-11-29 archive from AGENTS.md

These excerpts preserve the prior wording. AGENTS.md carries the current rules and supersedes the archived StackMarshal mandate.

````markdown
## StackMarshal orchestration — owner decision 2026-11-18

Use **StackMarshal automatically for substantial Zeus work**, then carry out
real implementation with the available MCP/terminal tools. It is an execution
ledger and guardrail, **not a substitute for doing the work**. Do not wait for
the owner to ask for a Run again when the work clearly qualifies.

Start a fresh, scoped Run **before implementation** if any of these applies:
multiple independent engineering lanes/subagents; a multi-stage migration or
new subsystem; core renderer/YouTube playback and blocking architecture;
native Work/Developer Agent permissions or security-sensitive integration;
release/installer/updater architecture; or a broad change spanning multiple
teams/modules with separate acceptance gates. Define a narrow objective,
expected changed surfaces, acceptance tests, stop conditions and ownership;
use the Windows wrapper (`powershell -NoProfile -File
scripts/zeus/start-stackmarshal-run.ps1 -Objective "<bounded objective>"`),
which probes `stackmarshal doctor`, launches a build Run and reports whether
it can really be verified. Equivalently use the installed CLI directly with
`stackmarshal start --mode build --workflow build --budget standard
--invocation "Use StackMarshal to manage <bounded objective>"`. StackMarshal
1.2.4 **requires the named-tool phrase** in the invocation and rejects a
bare project objective with `explicit_invocation_required`. Record the real
Run ID/checkpoint in
the handoff. Reuse a valid existing Run for the **same** continuing large
work instead of starting a duplicate. Select budget/workflow to fit the
task; never inflate a tiny change into ceremony. Ordinary localized fixes,
isolated UI polishing, unit tests and simple docs use direct MCP.

**Run lifecycle is real:** inspect `stackmarshal next`/state and record actual
task, tool activity and validation. Finalize or mark COMPLETE only when the
Run's own gates genuinely pass; never forge evidence, retroactively invent
steps or treat a source-only test as a physical native browser PASS. On real
completion checkpoint/document the result and commit the code. Incomplete
work must be checkpointed/stopped with a true reason, not left as a claimed
success. No automatic push, public release, signing, credentials access,
DRM/policy bypass or owner-profile manipulation merely because a Run exists.

**Mandatory nonblocking fallback:** if StackMarshal is unavailable, hits a
workspace fingerprint/permission error, cannot resume, or creates excessive
overhead without implementation progress, attempt at most one targeted
recovery; capture the error/Run ID, checkpoint or stop if supported, then
**continue implementing via direct MCP immediately** under the same product
requirements and normal Git/test gates. Do not burn turns on Run bookkeeping
or halt engineering to satisfy a broken orchestrator. A later large task may
start a fresh Run, but must not silently inherit an invalid historical Run.

Historical `20261113-104836-1f0a15bf` is **terminal INVALID_STATE** after
a real fingerprint failure and missing task-graph, execution records and
checkpoint. It was stopped with an honest recovery note on 2026-11-18; it is
**not COMPLETE**, and later Zeus commits must not be ascribed to that Run.

**Approved visual extension v1.1:** Read
docs/zeus/DESIGN_AMENDMENT_V1_1.md alongside the original canonical PNG.
**Approved v1.2 adjustment:** Also read
docs/zeus/DESIGN_AMENDMENT_V1_2.md: perceptibly floating ON-state
geometry/lightning and primary 1920x1080 review capture. V1.2 supersedes
v1.1 animation amplitude/timing, not the original visual identity.
**Owner-approved v1.3 motion:** Also read docs/zeus/DESIGN_AMENDMENT_V1_3.md:
compact controls, stationary lightning surround, bolt-only movement and
individually phased parametric SVG decorations. These are retained in the
approved v1.5 default visual language.
**Approved v1.4 controls:** Read docs/zeus/DESIGN_AMENDMENT_V1_4.md:
preserve the owner's accepted v1.3 motion, provide a persisted adjustable
80–125% control-size slider, and keep the typed interaction-cues bus silent
until an opt-in future sound adapter is authorized.

**Owner update, 2026-11-19:** The left rail is no longer the ordinary Browse
command surface. Zeus uses **top-only browsing**: tab list, address, reload,
Work, history, downloads, tool/settings menu and profile are reachable from
the permanent top bar. The old left-edge hover card is disabled. Settings
still opens its labeled left navigation; Work and explicitly opened tools may
retain a contextual sidebar/panel until those native views are fully migrated.
Closing them restores top-only Browse, rather than a permanent 56px rail.
Preserve native WebView2 placement and trusted tab/address projection when
changing this. See `docs/zeus/UX_ALWAYS_VISIBLE_TABS_V1.md` amendment.
Product-owned UI translations are rebranded by
`scripts/zeus/rebrand-product-i18n.mjs`; NEVER rename upstream Zephium
account, billing, hosted-provider or source-credit identities as Zeus.

**2026-11-18 owner deferral:** The Google/YouTube WebView2 sign-in parity
workstream is explicitly on hold. Preserve its unmet product gate, but do
NOT repeatedly research OAuth bypasses, start a renderer rewrite, or block
independent UI, blocker, performance, Work and release work on G1a. Only
reopen Google login architecture if the owner explicitly changes direction.

**2026-11-19 owner UX requirement:** judge Work/Developer Agent controls as a
person who is *not* an engineer. Do not expose the historical multi-click
`preflight -> 30s lease -> sample -> Stop` QA sequence as the main UX. The
current Work interface uses **one** `このページを診断` action, native
permission or explicitly pre-authorized diagnostic mode, automatic bounded sampling and native Stop, a plain-language
summary and optional detailed metrics. Technical terms/QA receipts are not
primary UI. Preserve native selected-document/permission checks; never
silently elevate a permission without the person's explicit settings choice.
See `NATIVE_DEVELOPER_READER_20261119.md`.
**Owner's later 2026-11-19 explicit Desktop permission rule:** do not use
Desktop/Computer Use to view, click, launch or interact with any local window
until the owner expressly approves that Desktop session. Earlier permission
for computer use does NOT carry forward. Source inspections, tests and builds
through the code bridge are a distinct non-GUI workflow. Implement safety
behind the existing interaction: do not introduce multi-step QA confirmations
or an extra user-facing control to compensate for internal authorization.
Aim to remove root causes of Zeus-generated warnings and errors, not hide
logs or disable evidence; the `developer-agent-fixture.html` intentionally
generates Console warnings/errors and aborted requests to verify detection.
**Native UI identity:** Zeus has a persistent top tabstrip AND sidebar/Work
replicas with the same `data-zephium-tab-id`; native Browse restore must
verify exactly one canonical `.zeus-top-tabstrip` row, not one marker in
the entire DOM. Ordinary top-tab selection must behave like browser tabs,
including when the Work canvas is open. See `CONTINUATION_20261119.md`.
**Before any continuation, read `docs/zeus/HANDOFF_20261118.md` and its
canonical G0–G7 goals; do not mistake extended G6 safety-contract work
for Chrome-replacement, account, blocker, UI or release acceptance.**
Also read `docs/zeus/CONTINUATION_20261119.md` for the current P0 search,
YouTube observer and StackMarshal Run checkpoint; newer factual source and
owner decisions supersede older historical next-action suggestions.
Product acceptance now explicitly includes G6 Work/Developer Agent and G7
external ZMA, separate from the running performance, UI and packaging lanes.
Do not turn source-presence checks into implicit consent, native credentials
access or a claim of AI-driven browser debugging.

Its current source-only Phase A report is
`docs/zeus/ZMA_PHASE_A_CHECKPOINT_20261116.md`; local CI file hashes prove
neither actual CI execution nor a safe signed release.

**2026-11-15 P0 reopened:** The owner-run Astra source audit completed and
was reviewed. Its original report is
`D:\広告ブロッカー\ASTRA_ZEUS_SEARCH_PERF_RERUN_20261114-190601-9156.md`;
the tracked synthesis and current test gate are in
`docs/zeus/ASTRA_SEARCH_PERF_REVIEW_20261115.md`. The source audit did
**not** identify the dominant cause of the owner's approximately four-second
Google search delay and did not execute a native benchmark. Continue P0
**in parallel** with separately owned Windows UI/packaging work, starting
with privacy-bounded, timing/correlation evidence and falsifiable conditions.
Do not shorten presentation/cover security waits, replace the engine or
claim Chrome parity because a model suggested it. No autonomous Astra launch.
````

### Task 004 handoff

The seven historical JS source-match suites were retired. Commands naming them in dated reviews and handoffs are historical evidence. The remaining `node --test scripts/zeus/*.test.mjs` suite covers current source contracts.

Work Lead applies the reduced prompt, 1,024-token ceiling and low-effort override to Groq's focused diagnostic and scroll requests. Codex uses the regular lead budget and reasoning policy with task instructions. The tool allowlist, objective-only context and native consent checks apply to both.

Rust regressions cover exact selected scope, stale navigation and receipts, lease expiry and Stop, and numeric redaction. Task 004 added cases for document changes across consent, private or unpresented views and foreign profiles, and both Codex focused tools retaining the regular output budget. The event test now exercises candidate revocation on pending presentation, failed navigation and view discard.

Windows verification passed with 60 Node tests, 29 focused app tests, 48 desktop QA tests, 20 engine tests and 9 supplemental desktop admission tests. The QA and Product checks passed with their existing Tauri configs, as did Rust formatting and the diff check. Node ran on the installed 24.15.0 because the pinned 24.18.0 could not be downloaded. Live WebView2, real provider calls and macOS remain unverified.
