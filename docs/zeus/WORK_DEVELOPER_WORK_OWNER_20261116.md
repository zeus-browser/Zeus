# Zeus Developer Agent — QA-only native Work ownership and revocation

**2026-11-16. Status: `WORK_OWNER_WIRED_NO_START`, not a working browser diagnostic MVP.**

## Existing code verified first

The Windows `work-product` feature constructs `WorkProductState` inside
`desktop/src/work_product.rs::install` after the suspended Shell is created.
Work already owns task admission, pending AI/Work preferences and shutdown.
Ordinary tab native navigation generations exist in the engine's
`NavigationEpochTracker`, but the Work product does **not** currently have a
trusted API to obtain an exact selected ordinary tab's profile, space,
window, committed document generation and navigation activity, so reusing
Work page leases or forwarding a tab ID from Svelte would be insufficient.

Windows also reports `system_password_autofill=false` in
`desktop/src/browser_credentials.rs`, and normal content WebViews use
`with_general_autofill_enabled(false)` in the engine's `host/construction.rs`.
Google/YouTube web sign-in and persistence remain separate **NOT_TESTED /
BLOCKED** product acceptance gates. No unauthorized or fake sign-in was
attempted.

## Actual change

The **isolated Zeus Native QA** Work owner now keeps one
`desktop/src/zeus_work_observe.rs::WorkObserveOwner` beside Work operations
and provider state. The runtime contains the already-tested
`ObserveAuthority` and an optional `EvidenceBuffer`, under one native mutex.
The owner begins with **no grant and no evidence**.

The following existing, privileged native Work paths revoke the authority
and clear evidence synchronously:

1. A **successfully admitted** `ai.enabled=false` or `work.enabled=false`
   request, **before** asynchronous preference persistence settles. Even if
   the store subsequently rejects the change, no previous consent revives.
2. Authenticated `work_pane_hide` after caller policy verification.
3. Desktop terminal shutdown, before Work task cleanup starts.

The code also defines `invalidate_if_changed` for future native navigation/
profile/renderer events. **This event source is NOT YET WIRED.** It will
clear evidence even if a future navigation returns to the same URL. The
synthetic grant-issuance helper and its positive/negative tests exist only
in `#[cfg(test)]`; runtime Work does not have any API for starting Observe.

There are **no new Tauri commands**, no user-facing start button, no CDP or
page probe, no cookie/password access, no external IPC, no provider input,
no runtime permission expansion and no change to ordinary Zephium's builds.
This native owner is not an invitation to use a model-supplied tab ID as a
real `BrowseDocument`.

## Test gate and next work

- `cargo check -p zephium-desktop --features zeus-native-qa --locked` must
  pass with the isolated `desktop/tauri.zeus-qa.conf.json` override.
- `cargo test -p zephium-desktop --features zeus-native-qa --lib zeus_work_observe::tests --locked`
  exercises synthetic in-process expiry/stop/invalidation, not browser tabs.
- `node --test scripts/zeus/work-observe-owner-contract.test.mjs` checks
  that the owner is strictly QA-gated and that accepted disable/close/
  shutdown run revocation before asynchronous cleanup.

**Executed in this checkout (2026-11-16):** the Windows Zeus Native QA
`cargo check` **PASS**; the four focused desktop owner unit tests
`zeus_work_observe::tests` **4/4 PASS**; focused Work/Observe/QA/visual
source contracts **25/25 PASS**; `rustfmt --check` and `git diff --check`
**PASS**. These are source/runtime-owner unit tests with synthetic documents,
not actual browsing or a real human-gesture authorization test.

**Next admission checkpoint:** obtain an exact trusted Shell/native
document witness with tab type, profile/space/window, navigation activity,
committed document generation and provisional-navigation invalidation.
**Continuation:** The two native **read-only witnesses** now exist, as
documented in [native document and Shell scope witnesses](WORK_DEVELOPER_NATIVE_DOCUMENT_WITNESS_20261116.md).
**Further continuation:** The internal [read-only native Work join](WORK_DEVELOPER_NATIVE_JOIN_20261116.md)
now rechecks both sources; no start control or data collection is enabled.
It remains uncalled by any UI and never grants Observe permission.
Tie user start/stop to a visible privileged Work control and the same
Rust actor. Qualify an actual Windows Work task and secure login/password
feasibility separately. Only after these gates are satisfied connect
the existing typed DOM/Console/Network evidence vocabulary to safe native
sources and keep provider disclosure separately approved.

The pure auth and evidence contracts remain documented in
`WORK_DEVELOPER_OBSERVE_CONTRACT_20261116.md` and
`WORK_DEVELOPER_EVIDENCE_CONTRACT_20261116.md`.

**Later 2026-11-17 continuation:** [Work-owned 30-second QA local lease](WORK_DEVELOPER_LOCAL_LEASE_20261117.md)
adds a main-chrome Start/status/Stop lifecycle, without page collection,
native physical-gesture attestation or model access. Earlier statements
above describe the state as of this 2026-11-16 checkpoint.
