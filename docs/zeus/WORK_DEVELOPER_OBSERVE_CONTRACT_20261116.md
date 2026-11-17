# Zeus Developer Agent: one-tab Observe authority — native policy preflight

**2026-11-16. Status: SOURCE_CONTRACT_ONLY, NOT_IMPLEMENTED / NOT_TESTED as a browser feature.**
This checkpoint extends the earlier
`WORK_DEVELOPER_AGENT_PHASE0_20261116.md` source audit and the goal in
`NATIVE_DEVELOPER_AGENT_TARGET.md`. It does **not** make the user-facing
Zeus Developer Agent operational or grant a model access to open tabs.

## What was actually implemented

`crates/zephium-core/src/zeus_observe.rs` defines a pure Rust,
**feature-gated** authorization contract. It uses existing Zephium IDs
(`ProfileId`, `SpaceId`, `ItemId`, `WindowId`) rather than invented string
tab IDs, and requires navigation and document generations as well.

The isolated `desktop/Cargo.toml` `zeus-native-qa` feature now selects
`zephium-core/zeus-developer-observe-contract`; all ordinary Zephium builds
and the eventual Zeus Stable release must retain separate feature/identity
decisions. No commands, WebView2 hooks, CDP sessions or provider tools are
registered. There is no runtime allocation until a **future trusted native
owner** explicitly constructs `ObserveAuthority`.

| Invariant | Code path and expected behavior |
| --- | --- |
| Default OFF | `ObserveAuthority::new()` holds no active lease |
| Explicit user selection | `start(DirectUserConsent::SelectedBrowseTab, ...)` refuses `No`; a future privileged UI must prove the gesture independently |
| Ordinary Browse tab only | `BrowseSource::Regular` admitted; Private, Work and Extension views refused |
| Exact document join | Profile, space, tab, window, navigation epoch, document generation and source all must match the current **native** state |
| No context-free reads | `admits(receipt, current, now)` requires the latest native snapshot; `None` (pending/closed/unknown) refuses and permanently retires the lease |
| Stop and navigation revoke | `stop()` and `invalidate_if_changed(None / changed document)` invalidate immediately; `Drop` destroys all active state |
| Single tab | A second `start` is refused while a lease is active; no implicit tab replacement or concurrent second observer |
| Limited lifetime | Positive duration, at most 60 seconds; exact expiry boundary and backwards time check fail closed |
| No replay | A process-wide atomic lease sequence increases on every grant (including after authority recreation); a revoked/expired receipt cannot read a new grant or regain access if returning to an old page |
| Never becomes a model capability | `ObserveReceipt` has an opaque private value, no Serde/IPC interface and redacted `Debug`; the policy contains no DOM/CDP/JS/HTTP/file methods |

## Required integration boundary — not yet met

`DirectUserConsent::SelectedBrowseTab` is **not proof of a native user
gesture** by itself. It is an input to a *policy*, so the next native
implementation MUST obtain this value only after validating an actual
privileged Work UI gesture and the real selected tab in the same actor.
The model/page may never provide this attestation or invent a
`BrowseDocument` snapshot. A selected tab's profile/space/window, document
generation and navigation must be read from the browser's own state.

The future integration MUST:

1. Qualify the existing Windows Work start/run baseline and the required
   Google/YouTube login / secure local password feasibility with the owner.
2. Design a privileged Observe start/stop control with visible status,
   default OFF and no grant from merely opening Work.
3. Store one `ObserveAuthority` in a native owner with a revocable
   lifetime, not as JS state or a provider token. Route navigation-begin,
   profile/space changes, close, renderer restart and Work shutdown to
   `stop`/`invalidate_if_changed` before any subsequent observation.
4. Before **every** read and before delivering its result to Work, recheck
   the current native document and the exact receipt. A read in flight must
   not deliver after a page change or authority stop. A valid authorization
   never exposes raw CDP/JS, request bodies or credentials to an AI model.
5. Only then add bounded, redacted DOM/Console/Network metadata for a
   **non-Liminal test site**, with negative tests for cross-profile,
   OOPIF, background tabs, debugger coexistence, secrets and stale grants.

If this contract's current zero-ID/epoch sentinels conflict with actual
native lifecycle values, **validate against runtime state and revise the
policy with tests**, not by silently marking an uncommitted document valid.
No release, live activity or performance impact is inferred from tests.

## Validation / acceptance

```powershell
Set-Location -LiteralPath 'D:\広告ブロッカー\Zeusproject'
cargo test -p zephium-core --features zeus-developer-observe-contract --lib zeus_observe::tests --locked
node --test scripts/zeus/native-qa-contract.test.mjs scripts/zeus/work-developer-phase0-contract.test.mjs scripts/zeus/developer-observe-boundary.test.mjs
```

This tests the **pure authorization contract** and QA feature boundary.
It is **not** Phase 1 MVP PASS, which requires real start/stop, a readable
DOM change, Console error and Network metadata on one consented live tab,
proof of redaction, page/renderer invalidation, resource budgets and Work
regression in an actual Windows browser.

The owner retains responsibility for real foreground Zeus tests; no QA
application is closed, navigated or restarted by this source-only task.

**2026-11-16 continuation:**
[No-secrets-by-construction DOM/Console/Network evidence schema and
time/lease-bound delivery checks](WORK_DEVELOPER_EVIDENCE_CONTRACT_20261116.md)
have now been added as a second **source-only** preflight. No live native
events, Work UI or provider integration were added.

**Work ownership continuation:**
[QA-only native Work lifetime and Stop wiring](WORK_DEVELOPER_WORK_OWNER_20261116.md)
connects the dormant authority to Work enablement and desktop teardown.
There is still **no live start/stop UI or native document attestation**.

## Source documentation reconciliation

- Earlier `WORK_DEVELOPER_AGENT_PHASE0_20261116.md` lists the native
  one-tab authorization contract as absent; this file records its **new
  source-only** implementation, not a working native Observe feature.
- `zeus/product.json` deliberately retains
  `developerAgentGoal.status="planned-not-implemented"`, consistent with
  the absence of any Work UI/native data connection. Its phase status can
  additionally cite this policy contract, without changing the product's
  implemented/accepted status.

**Later 2026-11-17 continuation:** [QA-only 30-second local receipt lifecycle](WORK_DEVELOPER_LOCAL_LEASE_20261117.md)
now calls this `ObserveAuthority` from the Work main-chrome Start path.
Earlier missing-Start descriptions are historical; this is **neither
tamper-proof human click proof nor a live page collector**. All per-read,
provider-delivery and native Windows acceptance gates remain open.
