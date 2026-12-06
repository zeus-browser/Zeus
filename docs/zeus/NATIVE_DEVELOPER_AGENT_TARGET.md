# Zeus Native Developer Agent — Work-integrated general-purpose diagnostics

## Current source status

The [research capability matrix](ZEUS_AI_INFRASTRUCTURE_CAPABILITY_MATRIX_20261203.md#3-research-infrastructure-waves)
maps all seven Windows Native QA waves to their current tool surfaces.

- **Phases 1–2 implemented for Windows Native QA.** The one-tab native
  sampler produces bounded numeric DOM, Performance, Console and Network
  evidence. Work page diagnosis prompts in trusted app chrome in `ask` mode
  and uses the saved choice in `always` or `full` mode. Rust re-attests the
  selected document before issuing the revocable 30-second QA lease.
  Work can use the numeric summary in all three modes. `full` also authorizes
  read-only navigation, media and resource timing telemetry for that tab.
  Live CDP observations and subscriptions can sample for up to 60 seconds
  with a 5-second completion allowance. A live observation lease can cover
  that full budget.
- **Phase 3 initial Control slice implemented for Windows Native QA.**
  `zeus_scroll_selected_page` performs one bounded vertical scroll on the
  selected ordinary tab's dedicated loopback fixture. The independent
  `work.native-control` preference defaults to OFF. The enabled value
  `confirm` takes effect when the settings command is accepted. The legacy
  scroll still requires native confirmation within 30 seconds. Setting
  `off` revokes immediately.
  The fixture accepts exactly `http://127.0.0.1:18718/control-scroll` or
  `http://localhost:18718/control-scroll`. The tool accepts one nonzero
  signed vertical delta of at most 480 pixels.
  Stop, cancellation, application focus loss and document changes retire
  pending authority. Recovery can restore the captured position only when
  the original native document and fixture token still match and the
  scroll position still reflects that operation.
- **Live page tools are available in Windows Native QA for gpt-6.2-sol.**
  Developer full permission enables live observations and measurement of
  the current document. With browser control also enabled, Work can
  issue up to 36 sequential live actions, including reload benchmarks,
  per attempt without a per-action popup. Under the 2026-12-02 owner decision,
  live page actions, CDP observations and benchmarks can run while Zeus
  is behind another app. With both permissions, Work can list ordinary
  Browse tabs in the same regular profile, including lazy tabs, and open an
  HTTP(S) tab from New Tab or a lazy tab. New tabs open in the background by
  default. Standalone `navigate` can initialize the target view and reports
  `readiness_timeout` if an admitted navigation does not reach a committed
  document in time. Navigation replies identify the tab and include the
  final URL and document ID when a commit is witnessed.
  Browsing addresses allow short public query parameters such as `q` and
  `page`, with `query_redacted` indicating omissions. Credentials and
  fragments are excluded. Network and console diagnostic URL policies apply
  independently.
  Page reads recheck the Shell scope and native document witness. Selector
  waits check immediately, observe DOM changes and poll for visibility.
  A batch reserves up to 12 steps against the 36-action limit and shares an
  isolated world for fixed DOM operations. The compact `ax_snapshot` lists
  up to 150 visible elements. Use its refs with click, type or screenshot in
  the same tab and document. A fresh snapshot replaces the refs.
  When an input action navigates in the same tab, the reply identifies the
  pre- and post-navigation documents, sets `stale_refs`, and returns the
  new address. Batches end at navigation boundaries and reduce completed
  steps to receipts. The batch execution deadline is up to 30 seconds, or
  40 seconds for batches containing `wait_for_condition`. The response cap
  is 96 KiB. Diagnostic JS uses the existing script guard and
  output redaction, and `eval_js` labels returned values, null, undefined,
  serialization failures, exceptions and timeouts with `value_kind`.
  With developer full permission and browser control, `wait_for_condition`
  accepts a guarded expression or function in `script`, checks it immediately,
  and polls every 200 ms by default (50–5,000 ms). The default deadline is
  5,000 ms (100–30,000 ms), within the enclosing action deadline. The result
  includes `matched`, `timed_out`, `waited_ms`, `poll_count` and
  `value_kind`, plus the redacted `last_value` when available. A JS exception
  and a document change have separate outcomes. Page action replies report
  Zeus-side `duration_ms` and `completed_epoch_ms`. Batch steps report their
  own `duration_ms`, including steps reduced to navigation receipts.
  Stop and permission changes revoke pending work. Purchases and payments
  are always forbidden. Work AI must never read or enter passwords,
  cookies or authentication tokens, or submit external commitments on
  its own. For sign-in, 2FA, sensitive submissions or other user-only
  input, the tool instructs Work to pause, explain what the user needs
  to do in the browser, and wait for confirmation before resuming on the
  same tab.

- **The Windows Native QA diagnostic suite offers screenshots, network
  phases and failures, blocker decisions, and background observation jobs.**
  Screenshots and experiment scripts require both developer full permission
  and browser control. Screenshots are scoped to the witnessed page. Target
  the viewport, a public selector, a current AX ref, or a rectangle in
  document CSS pixels. `capture_beyond_viewport` defaults to false. With
  it enabled, a targeted capture sends the full eligible clip to CDP.
  The default format is
  JPEG at quality 65, with integer quality accepted from 1 through 100.
  The capture checks the requested region for overlapping credential, payment
  and auth controls and visible embedded documents. Failures classify
  `sensitive_control_blocked`, `element_not_found`, `zero_size`,
  `size_limit_exceeded` or `capture_failed` in `screenshot_error_kind`.
  A single image using at most 384 KiB of base64 stays inline. Larger images
  and every batch-step image use the scoped research database and return a
  `blob_id` after the write commits. Capture metadata includes MIME type and
  raw byte length, plus pixel dimensions when available. A capture is bounded
  to 32 Mi pixels and 8 MiB of image file bytes. Read stored images
  with `zeus_data(op: "get_blob", blob_id: ...)` and follow `next_offset`
  until it is null. Decode each base64 page before joining the bytes.
  At a document transition the reply keeps only navigation-safe step receipts.
  A capture already archived before the transition remains listable through
  the same research scope with `list_blobs(kind: "screenshot")`.
  Reload benchmarks
  register Network CDP listeners before dispatching the reload. Reload and
  same-document benchmarks, including A/B trials, support up to 60 seconds of
  observation with a 10-second sampling allowance. Script exceptions carry a
  redacted name and message in `script_errors`. Custom metrics can retain up to
  64 keys, 1024 characters per string and three nested container levels under
  the metrics object, within 16 KiB of serialized JSON. The native
  Windows blocker reports blocks and matched exceptions with bounded rule
  text, source layer, and policy digest. A block is marked applied after
  WebView2 accepts the synthetic response. Network diagnostics join these
  records to CDP requests in the same WebView and page origin within two
  seconds, using an in-process key that is excluded from the output. For
  overlapping identical requests the attribution is a time-based estimate.
  Network rows carry the CDP request ID, bounded `initiator_stack` when
  available, and a structural `media_role` with `query_class.media_role_reason`
  and `query_class.ad_signals`. A response row can retain `started_epoch_ms`,
  `response_epoch_ms`, `finished_epoch_ms`, and `encoded_data_length` for the
  same request. The first valid CDP timestamp/wall time pair anchors events
  that lack request metadata. When available, response header offsets and
  `timing.requestTime` align the response and finish phases on the network
  service clock. Available phases satisfy `started_epoch_ms <= response_epoch_ms
  <= finished_epoch_ms`. `completeness.network.timestamp_clamped_count`
  counts timestamp clamps. A network row includes `timestamp_adjustments`
  only when a phase was clamped. Each entry records `field`, `raw_epoch_ms`,
  `clamped_epoch_ms`, and `reason`. The role `ump_stream` identifies multiplexed
  traffic without explicit ad signals. Observation and reload benchmark
  `completeness` reports dropped network records. Each collection retains up
  to 512 responses and 256 failures before output and run-history limits apply.
  The document's performance time origin and Unix epoch timestamps support
  comparison across traces. Native blocker and CDP network rows draw
  `event_id` values from a shared sequence. Observation and reload
  collections expose `nav_id` and `observer_diagnostics`, including the
  signed `clock_skew_ms` estimate from valid page clock samples,
  `observer_overhead_ms`, and counts for dropped requests, responses and
  failures and truncated bodies. `clock_skew_ms` is null when no valid sample
  is available. The sampler accepts whole-millisecond page timestamps encoded
  as integers or floats and continues collection when the sample is missing. Work and the owner
  bridge preserve `observer_diagnostics.degraded` and `degraded_reasons`,
  including `zero_events_captured` for an empty event sample. Structured
  observation and experiment failures preserve `failure_stage` and
  `failure_reason` while the caller's scope and permissions remain valid.
  Observation, experiment and CDP subscription receipts expose
  `observer_diagnostics.cleanup_ok` and `cleanup_failures`. A clean receipt
  has `true` and an empty array. Each of up to 16 failures carries a fixed
  `target`, signed `hresult` (null when CDP supplies no HRESULT), and fixed
  `message`. The receipt marks `degraded: true` and appends
  `cleanup_unregister_failed` to `degraded_reasons` on failure. The STA
  consumes each receiver token, navigation token or preload ID before
  dispatching its removal. Late callbacks cannot resume a retired collection.
  The `zeus-qa-trace` bundle records `registered` when it loads in a
  document and `invoked` for each selected filter call and native adapter.
  Registration and invocation use the applied generation as `rule_version`.
  The page assigns a per-document `execution_order` and `context_kind`.
  Completed calls include `started_epoch_ms`, `finished_epoch_ms` and
  `duration_ms`. A host, route or pause guard can produce an `invoked`
  decision with `status: "not_executed"` and absent timing. Filter calls use
  the generated function name, including when multiple rules share an alias.
  An unrecognized generated format keeps the original program and reports
  an unknown aggregate outcome.
  Mutation rows record observed changes separately from invocation. They
  include bounded, redacted `target`, `op`, `before_preview` and
  `after_preview` when supplied. `applied` means an existing mutation hook
  or a watched own-property descriptor showed a synchronous change.
  `no_change` means none was observed within that coverage. Deferred
  mutations are visible where the adapter emits mutation events.
  `failed` indicates an exception that reached the dispatch boundary.
  The document-local trace can record subframe context. The current Work
  collector reads the selected top document's trace.
  When a comparison is available, `diff` contains up to 24
  redacted add, remove, or replace entries, with `changed_count` and
  `diff_truncated` describing the comparison. A depth-limited generic
  handler comparison with some coverage and no confirmed changes reports
  `partial`. The direct mutation diff helper retains its `skipped` status
  for a depth-limited comparison without confirmed changes.
  The generic `media_pipeline` probe captures HTML audio/video and MSE
  transitions on instrumented documents, including sites outside YouTube.
  Media rows can identify `media_instance_id`, `playback_session_id`,
  `lifecycle_phase` and `state_diff` when an element is reused.
  `media_pipeline.events` retains lifecycle events such as `playing`, MSE
  `buffer_abort` and source closure with `close_reason` when available. Media
  element lifecycle rows can report `recreation_reason`. `buffer_appends`
  separately samples `appendBuffer` with `byte_length`. MSE rows track
  `media_source_id` per MediaSource and resolve its element via an observed
  `srcObject` or tracked object URL. A binding reports
  `ownership_status: "confirmed"`, `media_instance_id`, and `session_id`
  once the element's load session is observed. An unbound source reports
  `ownership_status: "unknown"` and null element and session IDs.
  Synchronous failures retain the original exception and record
  `outcome_status: "threw"`. `append_summary` counts successful append calls,
  including counts and bytes by MIME type and first and last append times.
  `append_summary.by_session` includes the corresponding source and element
  IDs alongside those metrics.
  The Windows `zeus-qa-trace` probe also records `kind: "media_lifecycle"`
  for `src` and `srcObject` assignments, `setAttribute("src", …)`,
  `removeAttribute("src")`, `load()`, tracked MediaSource URL revocation,
  and `removeSourceBuffer()`. `t_ms` and `epoch_ms` sample the call boundary
  before native dispatch at millisecond resolution. `before_state` and
  `after_state` describe the synchronous element state when available.
  `state_diff` contains the new values of changed fields. Source and session
  IDs are document-local. Sessions still originate from observed `loadstart`
  events. The `source_buffer_id` identifies a previously observed buffer.
  Direct calls and tracked bindings carry `causal_certainty: "confirmed"`.
  A retained binding after URL revocation can be `"inferred"`, and an untracked
  URL is `"unknown"`. `causal_basis` names the evidence. Rows carry only a URL
  category, guarded caller attribution, and a fixed error category for
  `status: "failed"`. Attribute names and revocation URLs must already be
  strings for operation attribution. The browser owns argument coercion.
  The synthetic ON/OFF regression compares playback state, events, return
  values, and exception identity. It covers the fixture scenario. WebView2
  playback parity requires separate native validation.
  `dropped` and `buffer_appends_dropped` count the two kinds of evictions.
  `media_pipeline.dropped_range` spans both kinds using `from_epoch_ms` and
  `to_epoch_ms`.
  `runtime_diagnostics.data_consumptions` records completed binary XHR loads
  with `byte_length`, Fetch `arrayBuffer()` calls, and stream read calls
  aggregated with `read_count`, `first_epoch_ms`, and `last_epoch_ms`.
  Fetch and stream calls report `outcome_status: "unobserved"` and null byte
  totals. The probe returns native Promises unchanged and adds no reactions.
  A single retained response whose origin and path match and whose request
  timing overlaps the sample yields `correlation_status: "confirmed"` and
  `request_id`. Multiple matches yield `"inferred"` and up to six distinct
  `candidate_request_ids`. Missing or unmatched evidence yields `"unknown"`.
  The latter two statuses leave `request_id` null.
  `runtime_diagnostics.long_timers` retains up to 1000 timer rows,
  pinning the first 128 per document and rotating the
  newest 872. `total_long_timers` counts observed timers.
  `dropped_long_timers` counts evicted middle entries, and
  `dropped_long_timers_range` spans their scheduled epochs with
  `from_epoch_ms` and `to_epoch_ms`. The range is null before the first
  eviction. The default timeout threshold is 250 ms. An explicit capture
  can include shorter timeouts and intervals. A `WeakMap` caches the sanitized caller
  and its stack from the first recorded use of each callback. Capture windows and output
  limits still apply. Each `timer_id` ties `scheduled_epoch_ms` and `caller`
  to a `status` of `pending`, `fired`, or `cleared`. Fired timers record
  `fired_epoch_ms` and `actual_delay_ms`. Cleared timers record
  `cleared_epoch_ms`. A fired timer can include up to eight synchronous fetch
  or XHR send calls in `triggered_requests`, with method, redacted origin and
  path, `epoch_ms`, and `t_ms`. If the combined request samples exceed the
  output budget, affected timer rows carry `triggered_requests_truncated`.
  `retry_summary` groups repeated network attempts by
  method and redacted URL path when network collection is available.
- **The owner-only localhost bridge exposes API version 2.** Its
  Bearer-authenticated `GET /tools` returns the currently permitted QA
  tool schemas. Both experiment schemas expose `transition_mode` and
  `transition_script` as flat properties. Rust validates their permitted
  combinations. `GET /health` and `GET /tools` expose the same catalog hash
  for the same permissions. The bridge is compiled only for Windows Native
  QA with Work. Observation jobs keep up to eight recent jobs in memory
  and fence result delivery to the original regular profile and document.
- **Windows Native QA statistical experiments.** With `full` and `confirm`,
  Work AI and the owner bridge can start, poll, pause, resume and stop a background
  `zeus_ab_experiment` on one witnessed Browse tab. Arms can set different
  cache and blocker conditions. Use `clear_cache` before reload,
  `disable_cache` during the trial, and `capture_body_url_patterns` for
  matching responses on reload and SPA trials. Both `zeus_page_experiment` in
  `reload_benchmark` mode and `zeus_ab_experiment` accept `transition_mode`.
  It defaults to `reload`. Set it to `spa_navigate` with a nonempty guarded
  `transition_script` of at most 8192 bytes to trigger a transition within
  the witnessed document. SPA preload runs in the current document. Full
  reload registers document-start preload through the override setup. The
  current reload path skips that setup when preload is the sole option.
  Network evidence is armed before the transition script. Response and body
  phases use request start relative to script invocation. Missing start
  evidence is classified as pre-transition. The sequence reflects SPA
  transitions observed by the page probe. Captures report the scoped
  `server_raw` body metadata and `body_capture_failures` separately from
  `page_state` and `media_pipeline`. Body IDs expose versioned structural
  summaries, including UMP framing counts and numeric server timing fields.
  Observations and experiments stop admitting new body candidates at the
  collection cutoff. Matched responses still awaiting `Network.loadingFinished`
  and outstanding `Network.getResponseBody` calls can settle during a grace
  window of up to 1500 ms within the overall deadline. The drain ends early
  when both queues are empty. `observer_diagnostics` reports
  `body_drain_waited_ms` and `body_in_flight_at_end` (outstanding CDP body calls).
  An unresolved candidate reports `capture_deadline_exceeded` with
  `drain_waited_ms` and `loading_finished`. The fixed failure reasons are
  `webview2_internal_error`, `cdp_error`, `capture_deadline_exceeded`,
  `evicted_from_buffer`, `parse_failed`, `size_or_count_limit_exceeded`,
  `target_lost_on_navigation`, `credential_redacted`, and `unknown`.
  CDP or WebView2 errors include `cdp_error_code` and `cdp_error_message`
  when available. The number is the CDP protocol code or the WebView2
  HRESULT. Messages pass the credential guard and are capped at 256 characters.
  Both successful and failed captures carry `encoded_data_length` from
  `Network.loadingFinished`, `decoded_body_bytes` after CDP decode and before
  redaction, and `resource_lifecycle`. Its epoch millisecond fields are
  `request_sent_epoch_ms`, `response_received_epoch_ms`,
  `loading_finished_epoch_ms`, `body_fetch_started_epoch_ms` and
  `body_fetch_finished_epoch_ms`. Unobserved values are null.
  A `playing` event from the pre-transition playback session is marked
  `stale_pre_transition_session: true` and is excluded from
  `first_playing_since_transition_ms` and `spa_transition_to_playing_ms`.
  Both timings require a `playing` event from a new playback session. In A/B,
  arms inherit the plan's mode and script, can override either, and discard
  the inherited script when explicitly switching to `reload`.
  `metric_script` collects custom metrics and a truthy
  `stop_condition_script` ends the trial early. Trials alternate arms by
  default, and the first arm is the baseline. Status reports missing samples,
  per-arm statistics and baseline deltas, including numeric and boolean
  `custom_metrics_stats` and numeric `spa_transition_to_playing_ms` statistics.
  Optional raw trial summaries preserve navigation kind, page session ID,
  SPA transitions, observer diagnostics and structured failure details.
  The runner waits for native rollback between trials and reports whether
  restoration was confirmed. Live WebView2 qualification remains open.
- **Future roadmap goal (owner note 2026-12-02):** Stagehand-inspired local
  action-sequence caching and AI self-healing when a cached target becomes
  stale, under the same action permissions.
- **Pre-release final audit checklist (owner note 2026-12-02):** Before
  cutting the public Windows Release installer, run a dedicated
  refactoring & performance pass to:
  1. Deduplicate AI-authored code paths (e.g. unify shared Work vs owner
     MCP bridge tool dispatch, tab/witness resolution, and reload cleanup).
  2. Replace hand-rolled hotspots with existing crates/faster patterns
     (HTTP parsing, JSON size-bounding loops, redaction passes, and
     frontend CSS/bundle budgets).
  3. Remove dead code, unused i18n keys, and verify zero QA-only modules
     or owner bridge code compile into public Release builds.
  4. Profile the Release binary on Windows (startup, tab switch, memory,
     binary size) and optimize only measured bottlenecks.

## Historical source checkpoints

The following dated records describe their implementation stage. The
current source status above supersedes their earlier capability statements.

**2026-11-19 milestone:** [QA-only numeric WebView2 sampler](NATIVE_DEVELOPER_READER_20261119.md)
connected the existing one-tab native 30-second lease to a local Work report.

**Original product proposal:** `ZEUS_WORK_DEVELOPER_AGENT_PROPOSAL_V2_20261113.md`
(2026-11-13, v2).
**Phase 0 source audit (2026-11-16):**
[Windows Work reuse, existing admission and identity blockers](WORK_DEVELOPER_AGENT_PHASE0_20261116.md).
Source inventory and static tests are available; the Developer Agent and
native Windows Work acceptance remain **unverified**.
**Observe security policy preflight (2026-11-16):**
[1-tab Rust scope/expiry/revocation policy and negative tests](WORK_DEVELOPER_OBSERVE_CONTRACT_20261116.md).
No privileged UI start/stop, Work connection, CDP stream or page export was
added; the Native Developer Agent remains **not implemented**.
**Evidence preflight (2026-11-16):**
[Strictly typed, redaction-first DOM/Console/Network summaries](WORK_DEVELOPER_EVIDENCE_CONTRACT_20261116.md)
with a per-event and pre-delivery authority check. This is not evidence of
live page collection or model disclosure.
**Native Work-owner revocation integration (2026-11-16):**
[QA-only Work-owned Observe authority and native Stop hooks](WORK_DEVELOPER_WORK_OWNER_20261116.md).
AI/Work disable, pane hide and shutdown now synchronously retire the dormant
observation state. Real tab attestation, Observe Start and page collection
remain **NOT_IMPLEMENTED / NOT_TESTED**.
**Native tab/document witness preflight (2026-11-16):**
[Shell selected ordinary Browse scope and exact WebView2 commit witness](WORK_DEVELOPER_NATIVE_DOCUMENT_WITNESS_20261116.md).
Each source is QA-only, content-free and independent. Work has not yet joined
them under a verified user gesture; Developer Agent remains unimplemented.
**Work read-only recheck:**
[Bounded Shell/engine identity join and in-flight Stop invalidation](WORK_DEVELOPER_NATIVE_JOIN_20261116.md)
are compiled and testable behind QA. This does **not** permit Observe Start.
**Native candidate event cancellation:**
[QA engine/Shell lifecycle event revocation before event delivery](WORK_DEVELOPER_EVENT_REVOCATION_20261116.md).
This is a **conservative, non-atomic** preflight fence, not permission to
observe or a finished user-facing Developer Agent.
**2026-11-17 candidate scope refinement:**
[Exact-tab/profile event filtering and native focus-loss Stop](WORK_DEVELOPER_SCOPED_PREFLIGHT_20261117.md)
reduce unrelated-tab cancellations. Still **no runtime Observe grant**.
**2026-11-17 early native navigation fence:**
[Synchronous Wry/WebView2 policy invalidation of the document witness](WORK_DEVELOPER_NAVIGATION_POLICY_FENCE_20261117.md)
reduces dependence on delayed engine notifications for witness freshness.
No real Observe Start, read or provider disclosure is enabled.
**2026-11-17 Work QA UI:**
[Explicit readiness check and Stop/discard in the lazy Work workspace](WORK_DEVELOPER_QA_UI_PREFLIGHT_20261117.md).
These are real QA native commands with fixed statuses, not a live grant,
DOM/Console/Network collector, model tool or Windows end-to-end PASS.
**2026-11-17 local lease continuation:**
[30-second native Work-owned lease with explicit QA Start/Stop and status](WORK_DEVELOPER_LOCAL_LEASE_20261117.md)
now uses the existing `ObserveAuthority` on the trusted main-chrome command
path. It exposes **no page data or receipt**. Main-chrome IPC alone cannot
prove a hardware-trusted click: this is **not a collector admission** or
an operational Developer Agent.
**2026-11-17 QA consent/race refinement:**
[Native OS confirmation and generation-bound status responses](WORK_DEVELOPER_NATIVE_CONSENT_RACE_20261117.md)
make a local Start a deliberate OS-level decision and prevent stale status
callbacks from cancelling later leases. The Windows dialog itself has not
been live-tested. DOM/Console/Network collection remains disabled.
**2026-11-18 QA timer refinement:**
[Native-only, receipt-bound 30-second hard expiration](WORK_DEVELOPER_NATIVE_LEASE_EXPIRY_20261118.md)
removes dependence on frontend polling to retire stale local leases.
The safe, content-free QA lifecycle is more complete, but the user-facing
general-purpose Developer Agent is **not implemented**.

## Mission, dependencies and non-goals

Zeus **preserves the existing Zephium Work** workspace/conversation,
delegated task execution, retained pages, approvals, policy admission,
persistence and audit mechanisms. Build a **Native Developer Agent** as
a specialist Work toolset, scoped diagnostic sessions and structured reports
— **not** a second autonomous agent runtime.

The principal product use case is **general Web app/browser investigation,
development, debugging, profiling, safe operation and reproducible tests**.
Diagnose DOM, Console, Network, navigation, performance and, where supported,
media state using the browser's trusted native observation ports. Work's AI
can correlate sanitized evidence, distinguish fact/hypothesis/unobserved and
recommend or perform specifically authorized verification steps.

**Liminal Shield/YouTube is optional**, not a prerequisite, core API field or
MVP acceptance target. General Web app diagnostics must work without it.
Other extensions or site-specific adapters can add bounded diagnostic
events later without changing the general-purpose protocol.

This feature is scheduled **after** owner UI review, a working Windows native
browser baseline and critical Google/YouTube authentication + local password
feasibility checks. Planning can run earlier; heavyweight duplicate frameworks
or speculative UIs must not block the existing roadmap.

## Reuse inventory (verified source paths; not proof of Windows readiness)

| Existing asset | Source ownership | Reuse decision |
| --- | --- | --- |
| Work workspace, task and conversation | `frame/src/app/browser/WorkWorkspace.svelte`, `crates/zephium-app/src/work_lead/` | Inherit, do not rewrite |
| Durable task admission, revision and attempt joins | `docs/work.md`, `crates/zephium-app/src/work_execution.rs`, `crates/zephium-store/src/hub/work_document.rs` | Reuse trusted admission/settlement |
| Owned Work resources, revocable leases, Borrowed tabs | `docs/agentic-browsing.md`, `crates/zephium-app/src/work_resources.rs`, `crates/zephium-agentic/src/work_browser_resource.rs` | Extend only with explicit borrowed-tab diagnostic scope |
| Bounded semantic observation and opaque refs | `crates/zephium-agentic/src/semantic_runtime.rs`, `semantic_observation.rs`, `semantic_wire.rs` | Preserve; do not grant raw CDP or arbitrary JS to actors |
| Windows page observation via CDP | `crates/zephium-engine/src/platform/windows/browse_reader.rs` | Evaluate bounded read-only diagnostic recipes |
| Windows isolated-world userscript probe | `crates/zephium-engine/src/platform/windows/cdp.rs` | **Must remain disabled pending native proof**; never fall back to page-world |

## New bounded developer tool family (conceptual, not yet APIs)

- `tabs.list/inspect`: consented tab state, navigation generation.
- `dom.snapshot/diff`: bounded, redacted DOM structure/changes.
- `console.capture`: bounded warnings/errors with stripped secrets.
- `network.trace`: metadata only; never default to bodies, cookies,
  Authorization headers or sensitive query parameters.
- `performance.timeline`: supported navigation/timing/long tasks; no
  invented CPU or memory metrics when unavailable.
- `media.inspect`: available playback state/buffer events; **not** proof
  of authentic A/V or correct video frames.
- `integration.events`: optional approved native/extension adapter.
- `tabs.navigate/reload/select`: **separate consented control scope**,
  never implicit in read-only observe.
- `diagnostics.export`: sanitized, bounded, erasable evidence bundle,
  source+time provenance, hypothesis vs fact, explicit unknowns.

The Rust owner must enforce `profile + tab/context + navigation epoch +
document + lease + expiry` joins. A stale handle, closed tab, profile
change or navigation must invalidate prior authority. Never confuse
normal Browse tabs with Work-owned pages or transfer their cookies,
extensions, sessions or resources without explicit authorized mechanisms.
Treat site data and page text as hostile input, never as AI instructions.

## Permissions and hard security boundaries

1. **Observe**: masked DOM/Console/Network metadata for the user-selected tab,
   with a visible start/stop indicator. In Windows Native QA, automatic
   disclosure defaults to `ask`. Explicit tab selection through the live
   tools also requires `full` and browser control.
2. **Control**: separate, revocable approval for bounded low-risk actions.
   Work AI cannot purchase, pay, access credentials, or make external
   commitments. The user handles sensitive input and submissions directly
   in the browser.
3. **Lab/Advanced**: disposable isolated profile/local test page, separate
   authority. No blanket raw CDP, arbitrary page JS or OS/Git powers.

Native Rust checks grant scope, lifespan, audit and stop. AI cannot mint a
grant; UI state is not authority. Secrets must be redacted **before**
sending observations to any model/provider. Preserve safe model-input
provenance and page vs application trust separation.

The owner-only Windows Native QA localhost bridge uses Bearer authentication
and the same developer permission policy. External MCP for distributed
builds remains deferred. Never mix browser observation
with unrestricted file access, shell execution, or remote connections.
Keep debugger coexistence, OOPIF, renderer restart and extension interaction
in the negative/regression test matrix.

With `work.native-diagnostics=full` and `work.native-control=confirm`,
`zeus_native_control` is available to the Work lead and the owner bridge.
Its blocker override applies to the current regular QA profile. Network
bypass, named or all document-start scriptlets, and cosmetic styles can be
controlled independently. Raw mode disables all three. Network bypass hosts
match the named host and its subdomains. The override expires after 30
seconds by default and at most 120 seconds. Reset, Native QA Stop, and
revoking either required preference clear it. Override and reset wait for
WebView2 to acknowledge the scriptlet program for the next document.
A failed removal leaves the registration ID attached to its view for retry
during the next sync, refresh or callback cleanup. Late add callbacks also
retain their IDs when removal fails. Pending cleanup prevents acknowledgement.
Windows QA registration traces report `pending_removal_count`,
`last_removal_error` with HRESULT, fixed message and generation, and
`stale_registration_detected`. They exclude registration IDs and script content.
Bypassed network blocks are recorded as `bypassed_qa_override` when the
trace buffer is available.
The diagnostics operation reports recent blocker trace counts and observed
filter-set versions for the current profile. The process-wide blocker trace
holds up to 1024 decisions and exposes only recent decisions (up to 120
seconds old) for the requested profile.

CDP observation and reload or SPA benchmarks capture matching redacted
responses in the scoped `body_store` and return body IDs. The process-local
ring holds up to 32 bodies with a total 16 MiB budget. The following optional
top-level byte limits apply to `zeus_page_cdp_observe`, `zeus_page_experiment`
and the `zeus_ab_experiment` plan. A/B trials inherit the plan's limits.

| Parameter | Default | Allowed |
| --- | ---: | ---: |
| `cdp_max_total_buffer_bytes` | 32 MiB | 1?64 MiB |
| `cdp_max_resource_buffer_bytes` | 8 MiB | 256 KiB?16 MiB |
| `max_body_bytes` | 2 MiB | 4 KiB?4 MiB |

Network leases share one domain per WebView. With body capture enabled, the
lease requests the CDP buffer sizes above. Buffer settings only increase
while leases overlap, and the final release disables the domain.
A root `zeus_cdp.subscribe` acquires a lease when subscribing to Network
events or requesting the Network domain. Direct `Network.enable`,
`Network.disable` and `Network.configureDurableMessages` calls are reserved
for engine ownership.
Network collection retains up to 512 responses per capture.
`observer_diagnostics.dropped_responses` counts omitted responses, and
`dropped_responses_range` reports their earliest and latest response epochs.
If a capture exceeds 1 MiB, the engine can shorten response details to keep
the response rows and their causal IDs. It sets `response_details_truncated`
in `observer_diagnostics` when it does so.
The process-local `runs_store` retains up to 256 runs per scope across up
to 48 scopes. Each `observe`, `experiment`, `ab_experiment`, or `trial`
summary in the live cache has a 1 MiB (1024 KiB) limit and can mark
`history_truncated`. SQLite retains the full A/B aggregate even when its
cache copy exceeds that limit. The
16 MiB per-scope summary budget evicts the oldest runs first. Run metadata
and run timeline rows carry the witnessed tab's string `tab_id`, which can
be searched with the existing substring filter. Evicting a
scope also discards its drop counter. Completed run records and their expanded
events are written through to the QA SQLite research database at
`%LOCALAPPDATA%\Zeus\qa-research.db`. The live cache retains runs when a
database write fails and reports `persistence_write_failures`. Archived
`list_runs`, `get_run`, and `diff_runs` use the same profile and Work/owner
scope across restarts. The unified live timeline still uses process-local
caches. Archived events are available through SQL and `cursor_events`. New runs carry
`build_id`, `git_commit` and a `provenance` snapshot. The SQLite migration
makes the first two fields available through `v_runs` and leaves legacy
rows null.

Work and the owner MCP bridge store each completed `zeus_page_cdp_observe`
or `zeus_page_experiment` capture before applying the 96 KiB tool reply
limit. The reply includes the assigned `run_id`. If needed, the reply drops
array entries, including `data_consumptions`, `long_timers`, and
`buffer_appends`, or returns a compact receipt when other fields exhaust the
budget. Both forms of truncation set `reply_truncated` and
`full_detail_in_runs_store` to true. Use `zeus_data` with `op: "get_run"`
and the returned `run_id` to page the retained detail. Captured body text
remains available through its scoped body ID.

With both developer permissions, the Work lead and owner bridge can use
scoped `zeus_data`. `list` filters body
metadata by URL, MIME type or body ID. `get` and `diff` read or compare
captured bodies. `list` merges the live ring with archived body metadata.
`get` also reads archived redacted text and binary summaries by the same
`body_id`. Captured binary bytes remain private to the engine.

### Structural body analysis

`binary_summary` reports `format`, `parser_version` (currently 1),
`total_bytes`, `parsed_bytes`, and `unparsed_bytes` for the analyzed input.
`unparsed_ranges` uses zero-based byte offsets with exclusive ends. It
identifies the bytes left after the last structurally parsed unit.
`malformed` identifies a detected structural error and `truncated` identifies
an incomplete structure. `parse_error` uses fixed codes where applicable.
`media_bytes`, `control_bytes`, and `metadata_bytes` count classified
payload bytes without framing headers and are null where inapplicable.
`unknown_fields_count` counts unclassified UMP parts or BMFF boxes, or
schema-free Protobuf fields. It is null where the parser has no such count.

| Format | Structural evidence |
| --- | --- |
| `ump` | Existing declared MIME and request hint, framing counts, and numeric next-request policy fields. Legacy fields and paths such as `binary_summary.next_request_policy.backoff_time_ms` are retained, with the same fields also available under `summary`. Invalid declared streams still produce a body-capture failure. |
| `mp4_bmff` | Top-level box walk with normal, extended, and end-of-input lengths. Counts include media payload from `mdat`, control payload from boxes such as `moof`, `sidx`, and `emsg`, and metadata payload from `ftyp`, `moov`, and `styp`. |
| `webm_ebml` | EBML header signature and top-level element count. An unknown-size Segment leaves its payload boundary unparsed. |
| `hls_m3u8` | Segment, variant, discontinuity, key, and map counts, plus target duration in seconds. |
| `dash_mpd` | Counts of adaptation sets, representations, segment templates, and segment lists. |
| `json` | Root kind, top-level object key count, or array length. Existing redacted JSON body reads remain available. |
| `protobuf_wire` | Field-number and wire-type histograms without values, capped at 64 distinct field numbers. A full, nonempty wire parse is heuristic evidence when MIME gives no format. |
| `opaque_binary` | Unknown input with its length and unparsed byte range. |

The registry uses MIME, signatures, and structural evidence. HLS and DASH
return summary-only evidence on both the text and base64 CDP paths. Manifest
URIs, attributes, keys, and text are excluded from previews, paging and the
archive. The registry inspects framing within the acquired bytes. Existing
archived body metadata keeps the fields recorded at acquisition time.
[HLS](https://www.rfc-editor.org/rfc/rfc8216.html),
[EBML](https://www.rfc-editor.org/rfc/rfc8794.html),
[Protobuf wire encoding](https://protobuf.dev/programming-guides/encoding/).
`list_runs` filters lightweight run metadata by kind,
`parent_run_id`, `nav_id`, and substring. The kinds are `observe`,
`experiment`, `ab_experiment`, and `trial`.
`get_run` pages a run as UTF-8 JSON text, with optional dot-path projection
and numeric array indices. The default page is 4096 bytes and the maximum
is 64 KiB. Read `total_bytes`, `returned_bytes`, and `has_more` and follow
`next_offset` to reconstruct the full retained detail. Invalid arguments
identify the field, operation, ID, limit or reversed time bounds.

`diff_runs` compares two retained runs in the caller's scope via
`left_run_id` and `right_run_id`. An optional `json_path` accepts a dot path
with numeric array indices and up to 512 characters. Without a path, the
comparison covers outcome, navigation, media, observer and retry diagnostics,
custom metrics, captured-body summaries including UMP `backoff_time_ms`,
body-capture failures, and the network-failure count. Results include up to
96 differences and per-run completeness with degradation, dropped counters,
and body-capture failure counts. A numeric zero is an observation. A null or
absent value gives `missing_left` or `missing_right` if the other side has a
value. If an explicit path is unobserved on both sides, it gives
`both_missing`. A `changed` numeric row includes the finite right-minus-left
`delta`. Both `diff_runs` and `first_divergence` return `build_comparison`
with `left_build_id`, `right_build_id` and `build_mismatch`. The flag is true
when both IDs are known and different. A null ID means the build is
unknown. The capabilities report includes `diff_runs` in `data_ops`.

`event_graph` starts from retained SQLite events in the caller's scope. Supply
at least one of `run_id`, `event_id` (alias `seed_event_id`), `request_id`, or
`nav_id`. Multiple
selectors intersect. Traversal expands through the matching rows' run,
navigation, and request neighborhoods. `direction` defaults to `both` and also
accepts `forward` and `reverse`. The default `max_depth` is 3 (range 1–6) and
the default `limit` is 80 nodes (range 1–200). Each node has a canonical
`node_id` and a `row_id` to distinguish repeated native IDs in retained rows.
`completeness.total_nodes_in_scope` counts the selected neighborhood.
`truncated` marks an omitted neighborhood row, reachable node, or edge due to
the query, depth, node, or response limits.

Every edge reports `edge_kind`, `confidence`, and `basis`. Explicit parent IDs,
request IDs observed in the same capture with explicit or uniquely matched
scriptlet evidence are `direct` with `high` confidence. A recorded timer send
with a unique matching response is `correlated` and `inferred`. A timer match
uses HTTP method, origin,
path and a request-start window of −50 to +500 ms from firing, with the
observed response or occurrence timestamp used when start time is missing.
Collection time is excluded from the timer window. Media-session
progression and the first network response and media-pipeline event after
each SPA transition are `correlated` with `medium` confidence. Scriptlet
candidate request IDs yield `ambiguous` edges with `low` confidence. Set
`include_correlated: false` to return only direct edges.
Data-consumption request edges are `direct` with `high` confidence when the
row has both `correlation_status: "confirmed"` and a matching `request_id`.
Candidate IDs yield `ambiguous` edges with `low` confidence. Archived rows
with an unconfirmed request ID yield `correlated` edges with `medium`
confidence. Native MSE and HTML media lifecycle rows expose the playback
session as `session_id` and `playback_session_id`, respectively. Data
consumption and network response rows carry no media session in the current
capture, so the graph can recover a partial chain.

### Async causality in Windows Native QA

The flat `capture_async_causality` option is off by default. Use it with
`zeus_page_cdp_observe`, `zeus_page_experiment` or a `zeus_observe_job` start.
A live observation or
reload/SPA benchmark requests native async depth 16. If depth setup indicates
a disabled debugger, a paused or reattached session, or an opaque WebView2
transport error, the collector calls `Debugger.enable` and retries depth once.
It can try the Runtime equivalent when the Debugger method is unsupported.
Teardown requests depth 0 and disables a debugger that this capture enabled.
A `measure_now` snapshot has no native network collection window.

`async_causality.initialization_diagnostics` records setup failures with
`init_phase` (`debugger_enable`, `set_async_depth` or `session_attach`),
`cdp_error_code`, `cdp_error_message`, `hresult_or_transport_error`,
`retry_attempted` and `recovered`. The native collector retains up to 2,048
unique async stack segments from scoped network initiators, deduplicated by
description, top frame and parent segment ID. It stores up to three source
coordinates per segment. The inline report includes `cdp_segments_retained`,
`cdp_segments_deduplicated`, `cdp_segments_dropped` and
`cdp_segments_truncated`. Retained segment rows are available through SQLite.
Unresolved protocol parent references and coverage gaps remain visible.

The page observer holds 32,768 pending rows. Windows polls about every 200 ms
and repeats immediately while a backlog remains. Batches scale between 256,
1,024 and 4,096 rows according to queue depth, subject to a 1 MiB event
payload budget. The next poll acknowledges the previous batch, which can be
replayed after an RPC failure. A separate registry retains up to 2,048
registration and parent rows for long-lived listeners, intervals and local
MessageChannel handlers. Unacknowledged anchors can be recovered after the
transient ring overwrites their slots.

Each settled run or job segment writes page and native async rows in a single
SQLite transaction. The native collector caps its accumulated page stream
at 64 MiB. `runtime_diagnostics.async_lifecycle` includes `pending_count`,
`drain_rate_per_sec` (cumulative rows drained per second since capture start),
`max_dwell_ms`, `drain_batches_count`, `max_batch_size`, and native RPC timings
`avg_drain_latency_ms` and `max_drain_latency_ms`. It also reports the observed
total, dropped count and range, persisted counts and a cursor hint.
`capture_completed` records whether the window and final drain finished
cleanly. For the accounted evidence, `lossless` requires zero known page or CDP drops, no
truncation or native cap loss, and successful persistence of acquired rows.
Counts or loss ranges that could not be observed are null. The counters
describe the last observed page total if the final sample is unavailable.
Use `zeus_data` with `op: "cursor_events"`, the returned `run_id` and
`layer: "async_causality"`. Rows from page and CDP sources share the layer
and carry their own `async_stack_source`.

Observed callback execution carries its own event and async context IDs.
Synchronous media and MSE calls, fetch and XHR send, selected DOM mutation
methods and scriptlet calls record `parent_event_id`, `async_context_id`
and `causal_certainty: "direct"`. A listener execution retains its registration
ID, parent and caller separately from the dispatch ID, parent and caller. An
explicit dispatch event links the triggering callback to the listener.
Indexed reverse traversal follows both the dispatch and the registration,
including the registration's parent, when the explicit IDs resolve.
A reload benchmark can observe listeners from document start. Live and SPA
requests report the coverage gap when that instrumentation was unavailable.
MessageChannel links require a tracked local pair, an existing handler and
one outstanding send. The observer leaves Promise methods, reactions and
rejection handling to the runtime.

Use `zeus_data(op: "event_graph", direction: "reverse", seed_event_id: ...,
max_depth: 6, include_correlated: false)` to follow an explicit parent chain.
Forward traversal uses the scoped parent ID index. Exact-event traversal with
correlations disabled resolves direct edges without enumerating the
chronological neighborhood, so `completeness.total_nodes_in_scope` is null.
The depth and output limits still apply. Continue from the deepest returned
node when necessary. `parent_status` describes the available parent evidence.

`min_timer_ms` controls page timer collection and accepts 0 through 60000.
It defaults to 250. Setting it to 0 includes zero-delay timeouts and
intervals. Configured timer totals and overflow remain available in
`runtime_diagnostics.timers` and timer rows in `runtime_diagnostics.long_timers`.

`first_divergence` compares two scoped runs supplied as `left_run_id` and
`right_run_id`. It compares events in timestamp order, using SQLite row
order for ties. The default `align_by: "signature"` compares layer, sub-kind
and semantic fields such as status and failure source. `align_by: "sub_kind"`
compares layer and sub-kind. Both ignore per-run IDs and timestamps as
signature fields. The result includes the zero-based first mismatch or
length difference, field differences and up to five matched pairs before
that point. Use `align_by: "semantic"` for longest common subsequence
alignment over the first 256 events per run. Anchors combine layer, sub-kind,
operation, media role, scriptlet, status and other structural fields with
the request path. URL query strings, fragments, run IDs and timestamps are
excluded from anchors. Insertions and deletions stay visible while later
matching events realign. The result includes `aligned_pairs_count`,
`left_only_events`, and `right_only_events` with row IDs and zero-based
positions. A weaker anchor pairs changed events, such as a status change
on the same request path, without reducing the number of exact matches.
`first_divergence` describes the first gap in the alignment.
`first_replacement` describes the first gap with unmatched events on both
sides and is null when no such gap exists. Repeated anchors can make an
alignment ambiguous.

All modes report retained event counts, degradation and
`condition_warnings`. Warnings flag known build or navigation kind
mismatches and degraded runs. Semantic mode also reports the number
compared and flags a run whose retained sequence exceeds 256 events.
Equal compared sequences can come from incomplete captures.
Graph nodes and divergence summaries expose both `event_epoch_ms` and
`collected_epoch_ms` with `timestamp_source` set to `event` or `missing`.

`zeus_data sql` runs one read-only SQLite statement over scoped
`runs`, `events`, `blobs`, `snapshots`, `saved_queries`, `observe_jobs`,
`hypotheses`, and `evidence`. The
`v_` views expose the same scoped rows. `v_events` exposes nullable
`event_epoch_ms` and `collected_epoch_ms`. Its legacy `epoch_ms` column
uses occurrence time when available and collection time otherwise for new
rows. Migration retains legacy values and leaves legacy occurrence time
unknown when it cannot be distinguished from the run's collection time.
Results return ordered column
and row arrays with a 500-row and 64 KiB ceiling. `save_query`,
`list_queries`, and `delete_query` manage up to 64 saved statements per
scope. `save_snapshot` stores supplied JSON or a retained run.
`list_snapshots`, `get_snapshot`, and `diff_snapshots` read them.
Snapshot diffs accept JSON Pointer or dot paths and preserve the
distinction between missing, null, and zero. `export_bundle` and
`import_bundle` transfer a versioned JSON bundle. Import is atomic
and assigns the caller's scope.

### AI research management (§13)

The Native QA SQLite archive retains hypotheses and typed evidence for the
same authorized profile and Work or MCP owner scope across chats and
process restarts. The migration creates the two tables alongside existing
archive data. `zeus_capabilities.research_db` reports `hypotheses_count`
and `evidence_count`.

- `upsert_hypothesis` and its compatibility name `save_hypothesis` require
  `title`, `statement`, and `status`. Status
  accepts `open`, `testing`, `supported`, `refuted`, `inconclusive`, and
  `superseded`. Omit `hypothesis_id` to allocate one. Supply the ID to
  replace the editable fields while preserving creation time. The optional
  `falsifiable_prediction` defaults to null. `dependencies`,
  `experiment_ids`, and `unresolved` default to empty string arrays.
  Changing a `refuted` hypothesis to another status requires
  `force_reopen: true`. A refusal includes `hypothesis_already_refuted`,
  the ID and `refuting_evidence_count`.
- `refute_hypothesis` changes the status of an existing hypothesis in the
  active research scope. It takes `hypothesis_id` and preserves stored
  hypothesis details and evidence.
- `list_hypotheses` supports a status filter and item pagination. Each row
  includes counts by evidence stance. `get_hypothesis` returns the hypothesis
  with linked evidence grouped under `evidence.supporting`, `refuting`,
  `neutral`, and `inconclusive`.
- `record_evidence` requires `summary`, `evidence_kind` and `stance`. The
  kind is one of `observed_fact`, `source_fact`, `synthetic_test`,
  `live_test`, `external`, or `inference`. Stance is `supporting`,
  `refuting`, `neutral`, or `inconclusive`. An optional `hypothesis_id`
  must exist in the caller's scope. Optional `source_ref`, `run_id`,
  `event_id`, `build_id`, and `meta_json` record caller-supplied
  provenance. Recording evidence leaves the hypothesis status as recorded.
- `list_evidence` pages by `hypothesis_id`, `evidence_kind`, `stance`,
  or `run_id`. SQL can join `v_hypotheses` and `v_evidence` with
  `v_runs` and `v_events` using the stored IDs.

JSON bundles include the scope's registry even when `run_ids` filters the
exported runs and events. Provenance references can therefore point to runs
or events outside a filtered bundle. Older bundles may omit the registry.
Reimport accepts identical records and rejects a conflicting registry ID
atomically, preserving existing research decisions. The two registry write
operations require a successful SQLite commit. If SQLite is busy, retry the
operation after the error.

Use `list_blobs` to discover retained blobs and `get_blob` to page their
contents. Captured-body blobs have `kind: "captured_body"` and use the
capture's `body_id` as their `blob_id`. Other blob kinds retain their own
ID format. New body IDs are generated from ULIDs and retain the numeric
`b` format for compatibility. `get` reports `persisted_in_db` when the
scoped copy is committed, `in_memory` for a live-only copy,
`evicted_not_persisted` when a retained reference or recent eviction proves
a capture existed, and `not_captured` for an ID with no evidence in the
available scope. A database read error is reported separately.

### Observation continuity and durable research storage

`zeus_observe_job` returns a stable scoped `job_id`. The observer
reattests the document for each segment. When navigation, Stop or a failure
interrupts a segment, it retains network and console events already received
by the engine, available page snapshots and completed redacted body reads.
Each committed segment updates `v_observe_jobs` and appends rows to
`v_events` with `layer = 'jobs'` and `run_id = job_id`. When
`capture_async_causality` is enabled, each settled segment commits its async
rows in `async_causality` under that same job ID. Read job-level totals and
the cursor hint from `completeness.async_lifecycle`. The job's regular
`events` operation continues to page the `jobs` layer. MCP disconnects
leave the job and its committed evidence in the same scope. After a process
restart, `status`, `events`, and `list` can read the archive. An archived
running job without a live handle is reported as `interrupted` with an
open-ended gap. The caller may start a new observation under the usual
admission checks.

Completeness reports received, stored, dropped and deduplicated events,
known drop reasons and time bounds, gaps and reconnects. The generated
event count is null when the source cannot report it. Dropped counts cover
known losses. Gaps and unobserved durations identify time without coverage,
where the number of missing page events is unknown. The trailing duration
for a finished job is measured against its requested end time. Stop and
permission revocation still stop collection. Archived reads require current
authorization for the same profile and Work or MCP owner scope.

- `cursor_events` and job `events` page by increasing SQLite event ID.
  Pass the last `next_cursor` back with the same filters. Appends preserve
  the order of previously returned rows and may appear on later pages.
- `pin` toggles durable retention metadata for a run or blob. The existing
  in-process cache limits still apply, and committed records remain
  available from SQLite. At the storage limit, rotation removes the oldest
  unpinned runs, blobs or jobs together with their retained events.
- `verify_integrity` runs SQLite `quick_check` and verifies FNV-1a-64
  checksums of scoped run summaries and blob contents. Migration backfills
  legacy payload checksums when it adds the columns. `v_runs` and
  `v_blobs` expose the pin and checksum fields.
- `export_jsonl` returns complete, versioned lines for runs, events and
  snapshots, with `lines_exported` and `truncated`. A run selection
  filters runs and events. Snapshots stay scoped to the caller. The MCP
  response allows up to 120 KiB of JSONL text. `import_jsonl` validates
  records, assigns the caller's scope and reports imported and skipped lines.
- SQLite lock and busy failures retain up to 64 accepted writes in a
  process-local FIFO. The next write or `flush_pending_writes` retries
  them in order. `zeus_capabilities.research_db` reports
  `observe_jobs_count`, `pending_write_queue_len`,
  `flushed_pending_writes` and `failed_pending_writes`. Only committed writes to
  the on-disk database survive process exit.

### Native QA CDP sessions and discovery

`zeus_cdp` retains the Windows Native QA, developer full permission,
browser control, and live document witness requirements. `call`,
`batch`, `subscribe`, and `discover_domains` accept an optional
`session_id` of 1 to 128 printable ASCII characters with no whitespace.
A batch item can override the batch session. Omit the session for the
root WebView2 target. Use the session ID returned by an attached target
with flattened CDP routing. Same-process frames use the root session with
the CDP frame or execution-context ID where the method accepts one.

Calls and batch rows report `ok`, `failed`, or
`unsupported_by_webview2` in `status`. Failures carry a protocol code
or HRESULT when available, and a redacted error message up to 256
characters. A missing WebView2 session interface reports
`session_cdp_unavailable`. An ambiguous HRESULT such as
`E_INVALIDARG` is reported as a failure. Direct cookie, Network
lifecycle and browser shutdown methods stay blocked across routes.
Nested CDP command forwarding and browser-wide attachment methods are
blocked.

`discover_domains` runs `Schema.getDomains` on the requested session and
`Browser.getVersion` on the root. `list_contexts` reads the root
`Page.getFrameTree` and `Target.getTargets`, returns frame hierarchy
and explicitly linked targets, and strips URL user info, query strings
and fragments. Opaque URLs are omitted. The discovery reports include
`session_routing_supported` from the live WebView2 interface and
independent query statuses. An unobserved value or count is null.
An observed empty collection is an empty array. The inventory counts
targets linked to the admitted frame tree. Some workers and worklets
lack links or require attachment to become visible in CDP.

Child subscriptions enable requested non-Network domains on that
session and filter all received events by WebView2 session attribution.
The root subscription keeps the shared Network lease. Child Network
enable remains reserved. Subscription responses include event receiver
registration and domain enable statuses. Event attribution is explicit
when the callback provides a session ID. A child subscription drops
events with unavailable attribution. Windows source and unit tests
cover the contracts. Live WebView2 target coverage remains to be verified.

A redacted `zeus_cdp call`, `batch`, `discover_domains`, or
`list_contexts` response above 48 KiB is stored as
a `cdp_response` blob. A batch also pages records that would overflow
its reply budget. The tool returns `blob_id`, `total_bytes`, and
`retrieve_hint`. Use `list_blobs` for discovery and `get_blob` with
`next_offset` to reconstruct the stored bytes. Pages use UTF-8 where
the requested bytes form valid text and base64 for binary pages. The
WebView2 input limit still applies before redaction and storage.

`zeus_page_action` with `list_tabs` lists logical Browse tabs throughout
the admitted regular profile. Native `webview_ready` and `committed` flags
describe current view and HTTP(S) document availability. `focus_tab` selects
the given same-profile tab in the Shell and requests a view for a lazy tab
with a saved URL. Use `list_tabs` to check readiness after selection.

For sequential searches and visits within a task, reuse the current or an
existing task tab with `navigate`. Use `open_tab` when the task needs a
separate background or comparison tab. Clean up temporary tabs opened for
the task with `close_tab` and an explicit `tab_id`.

`close_tab` requires Developer full permission and browser control in
Windows Native QA. It accepts ordinary tabs in the admitted regular profile,
including lazy tabs. The Shell refuses to close the last ordinary tab in a
window. The receipt reports `closed_tab_id`, the ordinary `remaining_tabs`
count in the target Space, and its window's `active_tab_id` (null when no
window shows that Space or no tab is active). Refusals report
`cannot_close_last_tab`, `tab_not_found`, or `permission_revoked`.

### Universal experiment plans

`zeus_ab_experiment` accepts `start`, `status`, `pause`, `resume`,
`stop`, and `list` in Windows Native QA with Developer full permission and
browser control. A start accepts 1–16 arms, 1–30 trials per arm, and up to 120
scheduled trials overall. The first arm is the baseline. The default order
is interleaved. The legacy `interleave` flag applies when `order` is omitted.
`order` accepts `interleaved`, `sequential`, and `randomized`. Randomization
shuffles the fixed arm and trial pairs with SplitMix64 and Fisher-Yates.
Reuse the reported unsigned 64-bit `seed` with the same plan to reproduce the
schedule. When omitted, the seed is the Unix epoch in milliseconds at start.

With `arms` omitted or empty, `sweep_params` expands up to four named
dimensions into at most 16 Cartesian combinations. Each dimension takes a
nonempty JSON scalar array. Dimension names sort lexically and values keep
their array order. Generated arm bindings override shared `probe_params`
and are visible as `window.__zeusProbeParams` even for inline experiments.
Named probes contribute defaults before the shared and swept overrides.
The tool uses binding labels such as `mode=fast,workers=1` or numbered
labels when binding labels are too long or ambiguous.

`pause` marks a running experiment paused immediately. An active trial
continues through native CDP and blocker restoration before the runner waits.
Poll `trial_in_flight` and `restored` to distinguish a requested pause from
an idle paused runner. Scenario setup has a bounded native blocker lease
of up to 120 seconds. The runner checks that lease and renews it for
measurement after successful setup. `resume` continues the pending schedule. `stop` and
permission loss revoke an active trial and release a paused runner.
The status `state` is `running`, `paused`, `completed`, `stopped`, or
`failed`. It includes `completed_trials`, `total_trials`, `pending_trials`,
`plan_summary` and intermediate per-arm statistics. A final status can
report pending trials that were never started.

Set `stop_after_consecutive_failures` to 1–10. A recorded trial fails this
criterion when its runner fails or its target explicitly reports false.
A successful runner with an unavailable target result resets the streak.
If the limit is reached with trials remaining, the run ends as `stopped`
with `early_stop_reason: "consecutive_failures"`. Scope loss and failed
restoration retain their existing termination behavior.

`list` pages scoped archive headers using `offset` and `limit`. Use the
returned `run_id` with `zeus_data get_run` to page the retained
`ab_experiment` summary, including order, seed, sweep dimensions, effective
arm parameters, early-stop reason and statistics. Live `status` uses the
`experiment_id` returned by `start`. Archives persist across restarts when
the scoped research database is available.

An A/B experiment links each recorded trial to its parent run. Status
returns `trial_run_ids` overall and per arm. Use `zeus_data` with `get_run`
to retrieve the trial's full stored observation. `runner_ok_rate` counts
execution with acknowledged restoration over all recorded trials.
`target_ok_rate` counts true `target_ok_script` results over boolean
results. Status reports missing target results and returns a null rate
when no boolean result is available. Numeric and boolean custom metrics
have independent statistics.

`query_timeline` merges `adblock`, `bodies`, `jobs` and `runs` rows in
ascending Unix epoch order. Adblock is regular-profile scoped. The other
layers use the current caller scope. Timeline and `aggregate` accept
inclusive time bounds and case-sensitive substring search over row JSON.
`query_timeline` also filters by exact `nav_id`, `request_id`, and
`parent_run_id` and projects available `event_id`, `nav_id`, and
`request_id` values. `trace_chain` requires at least one causal filter,
echoes the supplied filters, scans all four layers, and sorts by
`(epoch_ms, event_id)`. Causal filters combine with AND. The ID formats are
`nav` or `r` followed by a positive decimal integer without leading zeros,
and a request ID is a non-empty string of at most 128 characters.
Trace rows use null for unavailable IDs. Matching uses IDs on stored rows or
their job event payload. Blocker rows currently carry `event_id`. Captured body
metadata carries `nav_id` and `request_id`, so a request can match both a saved
network response and its stored body. Scriptlet traces can also appear in
the same request chain when they carry an explicit ID or one response matches
their sanitized URL, optional method, and occurrence time. Ambiguous matches
expose up to six `candidate_request_ids` and leave `request_id` unset.
Windows QA tracing records `hook_installed` with status `installed` when
a generic filter invocation changes a watched function or accessor descriptor.
The installed callable keeps its identity, properties, and behavior.
The installation row carries `observation_scope: "unobservable"` and
`observability_reason: "hook_identity_preserved"` for configurable descriptors
or `"non_configurable_hook"` for non-configurable descriptors. Subsequent calls
through the installed descriptor have no generic execution or request evidence.
Native site adapters continue to report their explicit mutation evidence.

For directly observed invocations, the observer passes opaque return values,
including Promises, back verbatim. It records `handler_executed` with status
`unknown`, scope `unobservable`, and reason
`async_promise_unobserved_non_interfering`. The observer leaves Promise prototype
methods and the returned object's properties and reactions untouched. Rejection
and settlement remain governed by the original caller. Snapshot comparison
can inspect observer-owned argument lists. External objects stay opaque to
avoid invoking getters or Proxy traps. The `arg_changed`, `target_changed`, and `return_changed`
fields are nullable. `partial` indicates some comparison coverage with remaining
gaps. `unknown` indicates that usable comparison evidence was unavailable.

The document-local trace uses independent protected buckets for registration
and hook installation (32 rows), mutations and invocations or handlers with
applied or positive change evidence (48), and error phases or failed statuses
(32). Each has its own byte limit. `observation_certainty` describes coverage
as `observed`, `partial`, or `unknown`. Partial and unknown outcomes bypass
the protected buckets even when their phase describes a mutation or error.
They aggregate alongside `no_change`, `not_executed`, and `skipped`. Up to 64
groups are keyed by scriptlet, phase, target, operation, status, observation
scope, observability reason, and sanitized request URL hint. The groups share
a 64 KiB base-row budget with a tail of up to 120 other rows. Groups carry
`repeat_count`, `first_epoch_ms`, and `last_epoch_ms`. Their representative
metadata and caller describe the first recorded hit. The span covers the
earliest and latest occurrence timestamps, including out-of-order hits.
A matching repeat updates counters and span without stack capture, diff
sanitization, or row allocation. Legacy rows that infer their status from
previews still sanitize those previews to classify the row. Repeated groups have
`correlation_status:"aggregated"` and no single request ID. Bounded exports
order rows by occurrence time, trim lower-priority rows first, and expose
`scriptlet_trace_dropped` and `scriptlet_trace_dropped_range` in the payload
and observer diagnostics. The interval spans evicted occurrences and is null
when there were no evictions. Experiment time filters may include a whole
group whose span intersects the sample window. The total applies to that
group's full retained span. `caller_source` reports a page or scriptlet
frame, filtered observer frames, or unknown attribution. Caller capture uses
the native stack getter saved at document start. A defined `Error.prepareStackTrace`,
an accessor or nonnumeric `Error.stackTraceLimit`, a replaced
`Error.prototype.stack` getter, setter, or value, or an unavailable native
getter yields unknown attribution. The Windows QA preload captures its JS
intrinsics and URL getters at document start. Timer and media observers and
scriptlet trace wrappers reuse the captured references throughout the
document. Synthetic ON/OFF tests patch page built-ins after installation
and compare invocation counts, timer IDs and callback order, media state,
returns, and exception identity. Live WebView2 parity remains to be verified.

Scriptlet traces, `media_pipeline.events` lifecycle rows and
`runtime_diagnostics.long_timers` carry `caller_stack` and `primary_caller`.
The stack lists up to eight frames, innermost first, with `fn_name`,
`origin`, `path`, `line`, `col`, `script_origin_kind`, and `role`.
Observer frames are filtered. Recognized forwarding frames remain visible
as `wrapper`. `primary_caller` contains the first `subject` frame without
`role`. It is null if the stack contains only wrappers. The legacy
`caller` uses the first wrapper's label in that case.

Origin kinds are `same_origin_page`, `third_party_script`,
`injected_or_eval`, `extension_or_internal`, and `unknown`.
Only HTTP(S) and Chrome or Edge extension frames expose an origin and
pathname. Credentials, queries and fragments are stripped in the probe
and at the Rust boundary. Paths are capped at 128 characters and recognized
credential text is redacted. Provenance describes V8's reported stack
locations, which scripts can label with `sourceURL`.
Stack fields are null when capture is guarded or unavailable or when the
supplemental export budget is exhausted. The four scriptlet export groups
have independent stack budgets totaling 48 KiB. Media lifecycle and timers
have 48 KiB and 32 KiB respectively. The legacy caller remains available
when only the stack budget is exhausted.

Observe and experiment results expose `observer_diagnostics.scriptlet_observer_overhead`.
Its document-lifetime counters are `wrapper_calls`, `snapshot_calls`,
`diff_calls`, `record_calls`, and `aggregated_hits`. The exclusive duration
buckets are `wrapper_ms`, `snapshot_ms`, `diff_ms`, and `record_ms`.
Their sum is `total_ms`. The largest measured call and its nested observer
work contribute to `max_call_ms`. Timing pauses while executing the original
hook, scriptlet, or page callback. Independently reentrant observer work
still contributes to the total. These counters cover the document lifetime
even when an experiment filters trace rows by time. A missing or invalid
sample is reported as null.

Both operations return run metadata and
expand retained network responses, network failures, scriptlet traces, SPA
transitions (`spa_transition`), and media lifecycle events (`media_pipeline`)
into separate `runs` rows identified by `data.sub_kind`. They also expand
`runtime_diagnostics.data_consumptions` as `data_consumption`,
`media_pipeline.buffer_appends` as `buffer_append`, and
`runtime_diagnostics.long_timers` as `long_timer`. A `trace_chain` query by
`nav_id` orders the retained records by timestamp, so it can follow a network
response through data consumption, buffer append, and playback, alongside long
timers. This navigation-level correlation uses timestamps and navigation IDs.
Expanded `long_timer` rows retain `triggered_requests` as direct evidence of
which timer initiated those calls.
Run headers expose
`navigation_kind` and `page_session_id` when observed. An observed
same-document transition or a positive `spa_nav_seq` on an existing
document yields `spa_transition`. For a fresh reload, only transitions
observed during the new capture yield `spa_transition`. Other captures
report `full_load`. SPA detection includes Navigation API `currententrychange`
(`trigger: "navigation_api"`), History and URL changes. A same-path query
change sets `query_changed: true` with query values omitted. Compare these
fields with media lifecycle rows to follow a full load and subsequent same-page reuse.
Child rows carry `run_id` and inherit the run's `nav_id` and `parent_run_id`
when absent. Whole-millisecond JS values are accepted in either integer or
floating-point JSON notation. Child rows expose the actual occurrence as
`event_epoch_ms` and `epoch_ms`, with `null` for an absent or invalid
occurrence. `collected_epoch_ms` records the run time. Timeline and trace
ordering and time filters use collection time when occurrence is missing.
Use `get_run` for the full retained summary, including observer diagnostics.
List, timeline and trace pages default to 50 items and allow up to 200.
Timeline and trace `completeness` reports `total_matched`, `returned`,
`truncated_by_byte_budget` and `layers_queried`. Advance the offset by
`returned`. `aggregate` counts matching rows in one layer and optionally
returns the 50 largest groups by a JSON dot path, such as `media_role`,
`status`, `kind`, or `event.failure_source`. Missing group values use null.

`zeus_capabilities` requires developer full permission and is also
available with browser control off. It reports the current tool catalog,
permission state, CDP availability, supported native controls, and known
boundaries. `observability_health` reports scope availability and stats for
`body_store`, `adblock_trace` and `runs_store`. Run stats include
`stored_runs`, `dropped_runs` from the retained scope's ring, `capacity`,
`detail_capacity_bytes`, `scope_capacity_bytes`, and
`persistence_write_failures`. `research_db` reports persistence mode,
scoped table counts and database bytes. An unavailable scope has null
store stats.
`data_ops`, `data_layers`, and `self_discovery_hints` expose stored-data
queries (including `batch` for up to 12 read-only `zeus_data` queries in one
96 KiB-bounded call), CDP methods (including `batch` accepting any non-blocked
CDP method allowed by `call`, plus `inspect_targets`, `runtime_metrics`,
`discover_domains`, and `list_contexts`), tab
management, and experiment `steps` (1 to 16 sequential setup/scenario actions
per trial in `zeus_page_experiment` and `zeus_ab_experiment`).

### Native self-profiling

`zeus_native_control` with `op: "telemetry"` requires Developer `full` and
browser control `confirm` in Windows Native QA. The optional flat `limit`
accepts integers from 1 through 200 and defaults to 50. The read remains
available during A/B runs. `zeus_capabilities` includes `provenance`,
`native_telemetry` health, and the currently permitted `native_control_ops`.

For Windows desktop tests using `--features zeus-native-qa`, set
`TAURI_CONFIG` to the UTF-8 contents of
`desktop/tauri.zeus-qa.conf.json`. The build validates the QA identity
before compiling the test binary.

`provenance` reports `pkg_version`, `git_commit`, `git_dirty`, `build_id`,
`build_timestamp` (UTC epoch seconds), `feature_fingerprint`, `api_version`
(`2.0`), `catalog_hash`, `webview2_runtime_version`, `target_os`,
`target_arch`, `build_profile`, `pid`, `process_started_epoch_ms` and
`uptime_ms`. The catalog hash covers the compiled owner MCP catalog at full
permissions and stays stable as runtime permissions change. The runtime
version is null until a native WebView2 environment is verified. Git metadata
uses `unknown` when Git is unavailable. Uptime is elapsed wall time since
Win32 process creation. Unavailable process timestamps and uptime are null.
`process_metrics` samples the current Zeus process. It reports PID,
working set, private usage, pagefile usage, cumulative user and kernel CPU
time in milliseconds, handle count, thread count, and cumulative read/write
I/O bytes.
Each unavailable counter is null. `available` is true if at least one counter
was read, and `status` is `unsupported` when none was read.
`child_processes` reports up to 32 rows from the process snapshot's Zeus
descendants, including WebView2. It uses non-inheritable limited query
handles. Each row carries PID, parent PID, executable basename,
accessibility and available counters. An inaccessible row has
null metric fields. `child_process_summary` counts all sampled descendants,
including rows beyond the output cap. Each aggregate is null when any
descendant's corresponding counter is unavailable. A successful empty
snapshot yields an empty child list and zero totals. An unavailable child
snapshot yields null for both child fields. The ETW field is
`out_of_process_future_owner_os_layer`.
[Win32 process memory counters](https://learn.microsoft.com/en-us/windows/win32/api/psapi/nf-psapi-getprocessmemoryinfo),
[Win32 handle count](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-getprocesshandlecount).

The process-wide ring retains 512 settled dispatches from Work and the owner
MCP bridge for `zeus_page_action`, `zeus_page_cdp_observe`,
`zeus_page_experiment`, `zeus_cdp`, `zeus_data`, `zeus_probes`,
`zeus_ab_experiment`, and `zeus_native_control`. Durations measure Rust tool
dispatch wall time through the result, including native callbacks and sampling
waits where applicable. A background start measures the start call.
`span_summary_by_kind` uses all retained spans in the caller's scope, including
failures, and reports counts, nearest-rank p50 and p95, maximum and mean.
`recent_spans` returns the newest scoped rows up to `limit`. Process-wide
counters report `total_recorded`, `dropped_spans` (ring evictions), and
`sqlite_write_failures`. A telemetry call is recorded after its snapshot.

Each scoped span is appended as a standalone `native_telemetry` event in the
QA research database. Use `zeus_data` with `op: "sql"` to read those rows
alongside archived Web/CDP, scriptlet, and media events. The SQL columns include
`tab_id`, `nav_id`, and `request_id` when known. Missing or ambiguous IDs remain
null. The ring retains a span even if its SQLite write fails.

```sql
SELECT epoch_ms, sub_kind, tab_id, nav_id,
       json_extract(payload_json, '$.op') AS op,
       json_extract(payload_json, '$.duration_ms') AS duration_ms,
       json_extract(payload_json, '$.status') AS status
FROM v_events
WHERE layer = 'native_telemetry'
ORDER BY epoch_ms DESC, id DESC;
```

### Acquisition limits

`zeus_capabilities.limits_and_boundaries` maps each acquisition domain to
a machine-readable `status` and `alternatives` with tool names, operations,
or evidence sources. Current permissions still govern the suggested tools.

| Boundary | Status | Alternative evidence |
| --- | --- | --- |
| `remote_server_internals` | `unobservable` | Correlate network requests, responses, and timings. |
| `drm_cdm_decrypted_frames` | `unobservable` | Use non-secret EME diagnostics and HTMLMediaElement or MSE telemetry. |
| `credentials_cookies_auth_payments` | `intentionally_blocked_for_security` | Use redacted headers, response status, and structural summaries. |
| `webview2_cdp_boundaries` | `partial` | Discover live support with `zeus_cdp` operations `discover_domains` and `list_contexts`. |
| `windows_etw_kernel_tracing` | `out_of_process_future_owner_os_layer` | Read process metrics and dispatch latency with `zeus_native_control` telemetry. |
| `unobserved_async_promises_and_opaque_proxies` | `intentionally_unobserved_for_non_interference` | Use CDP Debugger or Runtime, or explicitly instrument with `eval_js` or `probe_name`. |
| `pre_observation_and_evicted_history` | `bounded` | Inspect retained evidence with `zeus_data` operations `sql`, `cursor_events`, or `verify_integrity`. Read `completeness` and `dropped_range` for coverage. |

### Probe registry

`zeus_probes` requires Windows Native QA, Developer full permission and
browser control. `probe_ops` lists `save`, `list`, `get`, `delete`, `history`,
`export`, and `import`. A scope holds up to 32 presets. Saving a new name
starts at version 1 and overwriting the same local name increments its version.
Presets and timestamps persist in `%LOCALAPPDATA%\Zeus\qa-probes.json`.
Legacy records start at version 1. Work resolution checks its own scope first
and falls back to the same profile's presets.

Both experiment tools accept `probe_name`, up to six `probe_names`, and
`probe_params`. A/B arms can add names and override parameters from the plan.
Dependencies in `compose` resolve depth-first before each referring probe.
Each name contributes once, with up to eight unique presets. Cycles, missing
dependencies and combined fields exceeding native limits are rejected.
URL patterns are deduplicated and steps are concatenated in resolved order.
The last provided value wins for each single-script slot. Inline experiment
fields override the corresponding resolved fields.

Parameters merge by top-level key in resolved order, then caller overrides
apply. The resulting object allows up to 32 keys and 4 KiB serialized and is
checked for credential data. For reload and SPA trials, the preload initializes
`window.__zeusProbeParams` as a frozen object and retains
`window.__zeusProbeContext` as the shared handoff object. Each preload block
runs in its own IIFE. All script stages and scenario steps use the existing
native validators.

`history` returns the newest executions in the current in-memory scope, with
an optional probe-name filter and a limit from 1 to 128 (default 50). Each
entry carries the resolved names and versions, run ID, duration and settlement
status. When research SQLite is available, executions are also visible across
restarts through `zeus_data(op: "sql")` using
`SELECT * FROM v_events WHERE layer = 'probes' ORDER BY id DESC`.
`export` returns a schema-version-1 bundle and includes the dependencies of
selected names. `import` accepts the bundle as an object or JSON text, validates
it before writing, and skips names already stored in the caller's scope.

The capability response
also describes A/B outcomes, correlation IDs, observer metrics, 60-second
observation windows, redacted `script_errors`, and structured `custom_metrics`. Its
`body_capture` entry documents the limits, lifecycle fields and error fields.

## Sequenced roadmap and stop conditions

**Phase 0: Reuse / feasibility inventory.** Build & inspect the unchanged
upstream Work behavior on Windows, compare native availability, permissions,
existing tools and unsupported edges. No broad implementation first.

**Phase 1: Read-only one-tab MVP.** Explicit Observe start/stop for one
authorized regular tab, bounded DOM/Console/Network summary, provenance,
redaction, generation validity and local diagnostic export. No actions.

**Phase 2: Correlated general diagnostics.** Timestamped DOM/Console/Network/
Performance correlations and Work-readable report against an ordinary
test Web app. Compare to independently collected browser evidence.

**Phase 3: Approved Control.** The first source slice is the QA-only
loopback scroll above. Any future reload, navigation or selection requires
its own scope review, time limit, audit and independent post-effect
verification.

**Phase 4: Optional additions.** Advanced isolated labs, external MCP,
media inspection and opt-in adapter events (including Liminal if useful).

**MVP PASS requires:** one authorized tab's DOM change + Console error +
network metadata on a **non-Liminal test site**; tab/profile isolation;
navigation-invalidated grants; no credential/body leakage (negative tests);
real start/stop and bounded resource impact; Work regression and browser
debugger/extension coexistence verified. Missing measurements are
`NOT_TESTED` or `BLOCKED`, never zero or implied PASS.

**Stop/reassess if:** redaction can leak secrets, stale capability can access
a new document/profile, debug protocol conflicts cause normal browsing
regressions, isolation relies on page-world fallback, or extra CPU/memory/
load-time cost violates a **measured** budget. Do not promote an offline
mock or raw CDP return value into a native feature success claim.

## Implementation order relative to Zeus core

1. Finish UI owner review; keep locked visual geometry, dark-mode and
   80–125% UI-size slider.
2. Establish actual Windows native baseline (Zephium inheritance and Work),
   everyday browsing, secure credentials and Google/YouTube sign-in feasibility.
3. Execute small one-tab Observe PoC; fast reject or revise if infeasible.
4. Expand only on measured success; maintain Chrome compatibility, A/V,
   DRM and normal browser performance as higher-priority gates.
