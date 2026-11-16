# Zeus Native Developer Agent — redaction-first evidence preflight

**2026-11-16. Status: PURE_RUST_SCHEMA_AND_TESTS_ONLY.**
This implements the next bounded part of the [one-tab Observe authority](WORK_DEVELOPER_OBSERVE_CONTRACT_20261116.md), not a live
WebView2/Work diagnosis. The owner is using Zeus normally: no browser
launch, tab navigation, forced shutdown, profile read or provider call was
performed as part of this source task.

## Typed observation instead of collecting secrets to redact later

`crates/zephium-core/src/zeus_evidence.rs` is compiled only with the
Zeus QA `zeus-developer-observe-contract` feature. It deliberately has
**no String/URL/HTML/selector/message/header/body/cookie/token fields**.
The native diagnostic collector is required to reduce any page data into
only these types **before** it can be queued or sent to Work:

| Source | Allowed fields | Forbidden by schema |
| --- | --- | --- |
| DOM | Element/Mutation/ShadowRoot counters | Text, attributes, node IDs, element names, form values, page URL |
| Console | Warning/Error severity and count | Actual console message, stack trace, source URL, objects, evaluation |
| Network | Document/Script/Style/Image/Media/Other; response class, coarse latency bucket, count | Host, URL/path/query, headers, cookies, body, detailed timings, raw error message |

All counts must be in 0–1024. A single in-memory buffer holds at most
48 records; excess is rejected and counted with bounded saturation.
Timestamps are milliseconds **relative to the native consent session**,
not wall-clock identity. Nonmonotonic event times fail closed. No actual
performance conclusion can be inferred until native sources supply real
observations and external evidence validates them.

## Authorization at ingestion **and** delivery

`EvidenceBuffer::begin` requires the matching, valid `ObserveReceipt`,
selected native document and time. `record` rechecks all of these on every
event and `finish` performs the same native recheck immediately before
returning a `SafeReport`. A changed page/space/tab/profile, pending
navigation (`None`), explicit Stop, expiry or invalid time rejects
the operation and wipes previously buffered metadata.

The `SafeReport` type can only contain fixed Rust enums, non-sensitive
numeric counters and relative time. **It is NOT Serde/IPC-serializable and
is NOT automatically submitted to any model.** A later trusted Work
composition must enforce separate provider-disclosure consent and rerun
the grant/document check at the point of delivery. Actual user-consented
typed events must come from tested native sources, not a page-controlled
JS object claiming to be the current document.

## Validation and remaining blockers

```powershell
Set-Location -LiteralPath 'D:\広告ブロッカー\Zeusproject'
cargo test -p zephium-core --features zeus-developer-observe-contract --lib zeus_ --locked
node --test scripts/zeus/developer-observe-boundary.test.mjs
```

**SOURCE PASS requires** a bounded/categorized report, strict grant
enforcement during append and delivery, temporal invalidation, cross-profile
and cross-tab negative tests, and no raw strings in the schema.

**NATIVE MVP remains NOT_IMPLEMENTED/NOT_TESTED:** No privileged Work
Observe button, no grant issuer tied to a real user gesture, no exact
ordinary-tab document-generation adapter, no DOM/Console/Network capture,
no model-side report, and no live browser regression/CPU/DRM acceptance.
Google/YouTube identity and Windows password-manager feasibility remain
separate higher-priority product gates. Do not call this a functioning
Developer Agent or release it as a diagnostics tool.

### Discrepancy reconciliation

`WORK_DEVELOPER_OBSERVE_CONTRACT_20261116.md` previously listed the safe
diagnostic stream as a *future* step. This new code establishes only the
schema, capacity and delivery checks; the original plan's native connection
is **still pending**. `zeus/product.json` retains the correct
`planned-not-implemented` product status and records the new staged state.
