# Zeus Native Developer Agent — Windows Phase 0 source audit

**2026-11-16. Scope:** read-only inspection of the existing Windows source,
build wiring, admission, native page reader and prior Windows QA evidence.
This is **not** a live Work browser task or a working Zeus Developer Agent.
The owner is using the existing Zeus Native QA; do not interrupt their
foreground browser, navigate an authenticated page, or copy a profile.

## Product decision and exact source owners

The approved goal is `NATIVE_DEVELOPER_AGENT_TARGET.md`: retain the existing
Zephium **Work** conversation, task/approval system and agentic resource
lifetime; add a **general-purpose diagnostic specialist** to Work, not a
second agent framework. Liminal/YouTube diagnostics are optional and cannot
be required for MVP. Start with one manually consented, read-only ordinary
tab, then correlated DOM/Console/Network/performance facts, and only later
separately approved actions. Phase 1 must not precede an actual Windows
Work/browser baseline, UI review and critical identity/password feasibility.

| Component | Source evidence | Current disposition |
| --- | --- | --- |
| Windows desktop Work feature | `desktop/Cargo.toml` `default=["work-product",...]`; the `work-product` feature enables `zephium-app/work-runtime`, `zephium-agentic/provider-transport`, agent controller/runtime and Work composition | **SOURCE_PRESENT**, Work not intrinsically disabled in Zeus Native QA |
| Privileged Work start | `desktop/src/lib.rs` includes `work_operation`, `work_running`, selected model and preference commands; `work_product::install(...)` runs after native Shell initialization when `work-product` is built | **SOURCE_PRESENT**, no Windows end-to-end test here |
| Trusted operation admission | `desktop/src/work_product.rs` `admit_run()` uses `WorkOperations::admit(...)` against the selected profile; install respects `ai.enabled` and `work.enabled`; `selected_work()` cross-checks the profile | **SOURCE_PRESENT**, neither model selection nor operation completion tested |
| Existing Work execution | `desktop/src/work_provider.rs` composes `NativeWorkComposition::new(engine,store)` on Windows; `WorkOperationV1::Run` checks `WorkRuntimeIntent::BeginAgent`, command version and grant before selecting the lead model | **SOURCE_PRESENT**. Several older Work operation variants are **retired/refused**, not universally supported |
| Actual user-facing workspace | `frame/src/app/browser/Shell.svelte` lazy-loads `WorkWorkspace.svelte`; the latter maintains a selected work environment via `environmentSession()` and `WorkEnvironmentWorkspace` | **SOURCE_PRESENT**, Work v1.5 visual migration is partial |
| Bounded browse observation | `crates/zephium-engine/src/platform/windows/browse_reader.rs`: fixed CDP vocabulary in a fresh isolated execution world; page-scoped generation changes on navigation; reads/recipes and action calls use different entry points | **SOURCE_PRESENT**, not a blanket CDP grant; live debugger/OOPIF coexistence not tested |
| Existing Work leases/semantic snapshots | `crates/zephium-app/src/work_resources.rs`, `crates/zephium-agentic/src/work_browser_resource.rs`, `semantic_observation.rs`, `semantic_runtime.rs`, `semantic_wire.rs` | **SOURCE_PRESENT**; do not silently let a Work page lease grant access to a normal Browse tab |
| Local credentials and site identity | `desktop/src/browser_credentials.rs` returns `system_password_autofill=false`/passkey unsupported outside macOS; normal page `crates/zephium-engine/src/host/construction.rs` passes `with_general_autofill_enabled(false)`; `IDENTITY_AND_PASSWORD_TARGET.md` records Google OAuth embedded-WebView restrictions | **BLOCKED / NOT_TESTED:** Google/YouTube sign-in persistence, native password save/update/edit/delete/autofill and profile isolation have no Windows acceptance evidence |

## What is actually missing for the Zeus-only Developer Agent

1. A trusted **Observe start/stop** entry from Work for one user-selected
   *ordinary Browse tab*, default OFF; never infer consent from opening Work.
2. A Rust-owned authority that joins **profile, selected tab/context,
   navigation epoch, document, revocable lease and expiry**. Navigation,
   profile change, tab close and lease stop must invalidate it. UI and models
   cannot mint or extend such grants. Existing Work-owned resources do not
   themselves satisfy this new grant.
3. Explicit **read-only diagnostic recipes** for bounded/redacted DOM
   structure, Console warnings/errors and Network **metadata**. The existing
   semantic page reader does not establish that all three diagnostic streams
   are implemented, redacted and correlated for a normal tab.
4. A Work-readable, time/source-provenanced report that distinguishes
   measured facts, hypotheses and unknowns and supports **local, bounded,
   erasable export**. Redaction must happen **before provider/model input**;
   raw request/response bodies, cookies, auth headers, credentials and query
   secrets are not allowed.
5. Separate **Control** consent and audited verification for navigation,
   reload and selecting tabs, only after read-only MVP. No raw DevTools,
   arbitrary JS, OS command or unrestricted filesystem bridge. An external
   localhost MCP is optional, later and disabled by default.

## Gate matrix: observed evidence versus unverified claims

| Gate | Status | Required next evidence |
| --- | --- | --- |
| Phase 0 repository reuse inventory | **PASS (source only)** | Source paths/features above verified; no source runtime capability inference |
| Existing Windows Work opens and performs a real task | **NOT_TESTED** | Owner-approved isolated Windows QA run; model credential settings kept private; startup/work refusal details |
| Google/YouTube sign-in and restart persistence | **BLOCKED / NOT_TESTED** | Compliant embedded-WebView authentication feasibility and selected-profile acceptance |
| Native password save/update/edit/delete/autofill | **NOT_TESTED** | Separate secure storage/origin/profile policy and user-facing operations |
| Phase 1 manually selected tab Observe start/stop | **NOT_IMPLEMENTED** | Scoped Rust grant, visible indicator, revocation; safe no-action probe |
| Phase 1 DOM + Console + Network metadata | **NOT_IMPLEMENTED** | One non-Liminal local Web app; no secret/body leakage; changed-document/stale grant negatives |
| Phase 2 correlation and Work report | **NOT_IMPLEMENTED** | Native timestamps, evidence provenance, output schema and independent observations |
| Phase 3 approved action/replay | **NOT_IMPLEMENTED** | Separate revocable Control grant and post-effect check |
| External MCP and advanced lab | **DEFERRED** | Optional only; never a dependency of the first MVP |

**Immediate next bounded engineering task:** reconcile Windows Work's
actual one-task smoke, browser-reader support and the identity/password
feasibility with the owner. Then design the **read-only one-tab authority
contract and its negative tests** against the current Work lease and Shell
admission types; do not wire provider/CDP access before that review.

**2026-11-16 continuation:** A QA-gated pure Rust authorization contract
and negative tests now exist in `crates/zephium-core/src/zeus_observe.rs`;
see [one-tab Observe policy preflight](WORK_DEVELOPER_OBSERVE_CONTRACT_20261116.md).
This updates the above *source-only contract* task, **not** any Phase 1
MVP/Windows authorization/DOM/Console/Network pass status.

**Native Work owner now exists** for the dormant authority; see
[Work Observe revocation integration](WORK_DEVELOPER_WORK_OWNER_20261116.md).
The phase-0 source inventory is still not a Windows Work end-to-end PASS.
**Native witness continuation:** The native Shell and WebView2 each provide
a QA-only, content-free focused-tab/committed-document witness; see
[independent witness API and remaining joining gap](WORK_DEVELOPER_NATIVE_DOCUMENT_WITNESS_20261116.md).

Source-level gates can be checked with
`node --test scripts/zeus/work-developer-phase0-contract.test.mjs`.
The tests assert *wiring and known missing gates*, not native AI behavior.
If the established native profile/credential architecture cannot satisfy
Chrome replacement requirements, stop before deepening the diagnostic
agent and return a compliant architectural choice to the owner.

## Reconciliation with existing docs

- `zeus/product.json` already correctly records `developerAgentGoal.status`
  as `planned-not-implemented`; `WorkWorkspace.svelte` and native code do
  exist but **are upstream Work, not a Zeus Developer Agent**. Do not mark
  the feature implemented just because Work's UI is mounted.
- `docs/zeus/PRODUCT_NORTH_STAR_V1.md` originally had G0–G5 for the browser
  without an explicit AI completion gate, despite its Work/Agent mission.
  G6 now makes Work and the bounded Developer Agent independently testable;
  G7 specifies the separate maintenance scope.
- `zeus/COMPATIBILITY_GATES.md` had numbered extensions G1, sites G2,
  distribution G3 and stability G4, conflicting with canonical North Star
  G1 UX / G2 extensions / G3 site / G4 design / G5 release. The detailed
  checklist is now aligned with the canonical naming.
