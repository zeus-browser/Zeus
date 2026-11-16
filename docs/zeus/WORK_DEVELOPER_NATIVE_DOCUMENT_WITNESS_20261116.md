# Zeus Developer Agent — native selected-tab/document witness preflight

**2026-11-16. Status: `NATIVE_WITNESSES_AVAILABLE_UNJOINED`, NOT a live Observe MVP.**

The earlier [Work owner](WORK_DEVELOPER_WORK_OWNER_20261116.md) holds a dormant
Rust `ObserveAuthority` and discards its metadata on Work disable, pane
hide and shutdown. It must not issue grants until the real Shell actor and
native WebView2 host independently establish *which exact document* the
person selected. This checkpoint implements those two narrow read-only
witnesses **without connecting them to a grant issuer or any AI model**.

## 1. Native committed-document witness

The Windows QA-only engine feature
`zephium-engine/zeus-native-document-witness` adds an internal
`WebviewEngine::zeus_native_document_witness(tab, profile, done)` query,
run through the **existing host main-thread admission queue**. It checks:

- The exact `ItemId` maps to an existing WebView2 and exactly the requested
  `ProfileId` in a Default/Persistent partition (not Ephemeral).
- Native `presentable` and exact chrome presentation permit are both true.
- The native navigation tracker has a committed HTTP(S) main-frame document,
  not `about:blank` or an error document.
- The latest irreversible **navigation activity** equals that committed
  epoch. A provisional navigation or a failed navigation that restores the
  old page cannot reuse its old identity as a new Observe grant.

The result has only a profile ID, tab ID and committed main-frame epoch.
`committed_generation` currently mirrors the same native epoch; it is
**not** proof of an independently measured frame/document generation.
No URL, title, DOM, Console, Network, cookie or page data leaves the engine.
The callback returns `None` on any dispatch or native refusal.

## 2. Focused ordinary Browse Shell witness

The separate QA feature `zephium-app/zeus-observe-shell-witness` adds
`Handle::zeus_selected_browse_scope()`. The Shell actor, **not a model or
caller-supplied tab ID**, selects a focused main browser window and its
current single tab. It refuses absent focus/visibility, inactive profile,
incognito, split tabs, Work-owned panes, browser-owned pages, extensions,
unloaded/pending/failed pages and non-HTTP(S) addresses. The closed result
contains only `profile + space + window + tab` IDs, no page data.

Its dispatch/actor mailbox returns `None` on queue failure or shutdown.
It is only a **scope witness**, not proof that the human clicked an Observe
button. A cached Shell witness must never become a capability.

## 3. The remaining critical join

**NOT_IMPLEMENTED:** The Work owner must request the Shell witness, then
the engine witness for the exact `(profile,tab)` pair, then **requery and
compare the Shell and native engine identities** immediately before any
grant, ensuring one consistent navigation activity and surviving tab/window
selection. It must also prove a genuine direct privileged Work user gesture,
expose an explicit Observe Start/Stop indicator, and retire on provisional
navigation/close/renderer crash *before* events are read. No model/page
code may provide either witness. The isolated Work windows/identity and
Google/YouTube password feasibility gates remain separate.

The existing `BrowseDocument` policy contains both a navigation epoch and a
document generation, but the engine currently has only the single process-
global native committed generation; do not invent a second fact. Until
the bridge defines an appropriate true generation join, do not synthesize
two different IDs or claim it is independently verified.

Tests and source gates:

```powershell
Set-Location -LiteralPath 'D:\広告ブロッカー\Zeusproject'
node --test scripts/zeus/native-document-witness-contract.test.mjs
cargo test -p zephium-engine --features zeus-native-document-witness --lib zeus_witness --locked
cargo test -p zephium-app --features zeus-observe-shell-witness --lib zeus_shell_witness --locked
```

These are offline, source-and-state tests. A real consented one-tab
DOM/Console/Network capture is still **NOT_TESTED / NOT_IMPLEMENTED**.

**Executed on 2026-11-16:** Zeus Native QA desktop `cargo check` **PASS**;
Shell-focused witness Rust unit tests **2/2 PASS**; the engine's native
navigation witness Rust unit tests **3/3 PASS**; related Node source/QA/
Work safety tests **29/29 PASS**; `rustfmt --check` and `git diff --check`
**PASS**. No GUI browser or private profile was opened or manipulated.

### Existing-doc reconciliation

`WORK_DEVELOPER_WORK_OWNER_20261116.md` previously described the exact
focused Shell/native document witness as missing. Both *read-only sources*
are now implemented and separately tested, so that statement has been
updated with this link. The **critical joining + direct user consent**
remains missing; `zeus/product.json` stays `planned-not-implemented` and
may not claim a functioning native AI agent based on these source tests.
