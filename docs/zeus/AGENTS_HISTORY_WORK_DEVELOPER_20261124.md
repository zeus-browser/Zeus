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
