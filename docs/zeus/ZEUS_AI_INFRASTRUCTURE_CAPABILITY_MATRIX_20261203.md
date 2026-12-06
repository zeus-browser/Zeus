# Zeus AI Native Browser Infrastructure — Capability Audit Matrix (§25)

**Updated:** 2026-12-06

**Scope:** Windows Native QA (`zeus-native-qa` + `work-product` + `zeus-qa-trace`) shared by internal Work AI (`gpt-6.2-sol`) and the owner-only localhost MCP bridge (`GET /tools` API v2 -> `D:\MCPサーバー\server.mjs` v2.0.0).  
**Release Isolation:** The owner MCP bridge and QA-only overrides remain compiled strictly behind `zeus-native-qa` and are excluded from public Release builds.

## 1. Exposed Tool Surface (Dynamic Catalog via `GET /tools`)

| Tool | Required Permissions | Core Capabilities |
|---|---|---|
| `zeus_page_action` | `full` (mutations/tabs/eval/condition waits/screenshot/batch require `confirm`) | `ax_snapshot` (up to 150 visible interactive refs `e1`..`e150`), `query_dom` (up to 100, with expanded structural CSS attribute selectors like `data-*`/`aria-*` while blocking `value` and secret-named attrs), `click`/`type` (selector, coordinates, or `ref`), `press_key`, `navigate`, `reload`, `back`, `forward`, `wait`, `wait_for_selector` (immediate check and MutationObserver), `wait_for_condition` (immediate guarded JS, then bounded polling), `batch` (up to 12 steps sharing one isolated world + `after` state), `eval_js` (redacted, with explicit `value_kind`), `screenshot` (JPEG or PNG, optional beyond-viewport selector/ref/rect clip, typed failures, durable batch and oversized captures), `adblock_log`, `runtime_config`, `open_tab` from New Tab or lazy tabs, `list_tabs` (includes lazy tabs and reports `webview_ready`, `committed` and `query_redacted`), `focus_tab` (selects a same-profile tab and requests a WebView for a lazy tab with a saved URL), `close_tab` (explicit same-profile ordinary tab ID, with a refusal for the last ordinary tab in a window). Reuse a task tab with `navigate` for sequential work. Use `open_tab` for a separate background or comparison tab and `close_tab` to clean up temporary tabs. |
| `zeus_page_cdp_observe` | `full` (`tab_id` requires `confirm`) | 500–60,000 ms live sampling of network phases, initiators and bounded `initiator_stack`, `failure_source`, `response_origin`, long tasks, classified console, `youtube_timeline`, `scriptlet_trace` and blocker rule provenance. Structural media diagnostics include `media_role` (including `ump_stream`), `query_class.media_role_reason` and `query_class.ad_signals`. Includes scoped body capture with configurable limits, collection `completeness`, `tab_id` and `epoch_ms`. |
| `zeus_page_experiment` | `full` (`reload_benchmark` & `script` require `confirm`) | `measure_now` and `reload_benchmark` (1.5–60s). A benchmark accepts `transition_mode` with `reload` (default) or `spa_navigate`. SPA requires a nonempty guarded `transition_script` of up to 8192 bytes. Both modes support scoped `capture_body_url_patterns`, 1–16 sequential `steps`, and `probe_name` presets. Full reload registers document-start preload when temporary URL blocking, cache clearing or temporary cache disabling activates override setup. SPA applies preload to the current document and reports `spa_transition_to_playing_ms` when observed. Both support temporary blocking, diagnostic scripts (with redacted `script_errors` and structured `custom_metrics` up to 64 keys / depth 3 / 16 KiB) and cache controls. |
| `zeus_observe_job` | `full` (`tab_id` requires `confirm`) | Async observation for 5 to 120 seconds, with eight live job slots. Scoped SQLite jobs retain available partial segments and completeness across navigation, Stop, disconnect and process restart. `status` filters by `kind` and `query`, `events` uses an event cursor, and `list` pages archive headers. A job interrupted by process exit is reported with an open-ended gap. |
| `zeus_cdp` | `full` + `confirm` | Root and attached-session CDP calls, up to 12 sequential batch commands, and up to 16 subscribed events for 500 to 60,000 ms. Batch items can override the top-level session. Structured call status, redacted protocol errors, and per-event session attribution. `discover_domains` probes the live session and root browser version. `list_contexts` reports the frame tree and linked targets with sanitized URLs and independent query statuses. `inspect_targets` and `runtime_metrics` remain available. The root Network subscription shares an engine lease. Direct Network lifecycle, cookie and browser shutdown methods are blocked on both routes. Call, batch, and discovery results above 48 KiB return scoped blob receipts. Live WebView2 multi-context verification is pending. |
| `zeus_native_control` | `full` + `confirm` | Profile-scoped temporary QA overrides with TTL auto-expiry and a WebView2 scriptlet refresh acknowledgement. `raw_mode` (disables network blocking + scriptlets + cosmetics for pure WebView2 comparison), `disable_network_blocking`, `disable_scriptlets`, `disabled_scriptlets` (named scriptlets), `disable_cosmetics`, `bypass_hosts`, and immediate `reset`. Read operations are `diagnostics` and `telemetry` (process counters, build provenance and scoped spans, with a flat `limit` of 1–200, default 50). |
| `zeus_ab_experiment` | `full` + `confirm` | Async 1–16 arm runner with 1–30 trials per arm and a 120-trial plan cap. Supports interleaved, sequential and seeded randomized schedules, plus Cartesian `sweep_params` with up to four dimensions and 16 combinations. `pause` and `resume` cooperate at restored trial boundaries, and `stop_after_consecutive_failures` can end a run early. `status` returns the seed, pending trials, arm bindings and live statistics. `list` pages scoped archive headers, with full aggregates retrieved through `zeus_data get_run`. Transition mode and script can be set on the plan and overridden per arm. An explicit `reload` arm discards an inherited SPA script. Supports native and CDP overrides, diagnostic metrics and stop predicates. Reports linked `trial_run_ids`, restoration, missing samples and baseline deltas, including `spa_transition_to_playing_ms`. Optional raw trial summaries retain navigation, failure and observer diagnostics. `runner_ok_rate` uses all recorded trials. `target_ok_rate` uses boolean script results and is null when none are available. |
| `zeus_data` | `full` + `confirm` | `list` / `get` / `diff` read captured bodies. `list_runs` filters metadata (tagged with `tab_id`) by kind (including `trial`), `parent_run_id`, `nav_id` and substring. `get_run` projects retained detail by dot path and pages UTF-8 JSON text in up to 64 KiB, reporting `total_bytes`, `returned_bytes`, `has_more` and `next_offset`. `diff_runs` compares two scoped run IDs and reports changed and missing observations with per-run completeness. `query_timeline` and `trace_chain` expose causal rows (with `tab_id`). `aggregate` counts one layer with optional substring and time filters and returns up to 50 dot-path groups. `batch` runs up to 12 read-only queries in one 96 KiB-bounded call. Research operations include scoped read-only SQL, saved queries, blob paging, snapshot capture and diff, JSON bundles, bounded JSONL, event cursors, pinning, integrity checks and a pending-write flush. `list` and `get` resolve captured body IDs from SQLite after ring eviction. |
| `zeus_probes` | `full` + `confirm` | Versioned scoped presets with `save`, `list`, `get`, `delete`, `history`, `export`, and `import`. Supports depth-first composition, parameter overrides, guarded scripts and scenario steps. Presets persist in `%LOCALAPPDATA%\Zeus\qa-probes.json`. Execution history is retained in memory and stored in the research SQLite events layer `probes` when available. |
| `zeus_capabilities` | `full` | Active tools, permissions, build provenance, native telemetry health, permitted `native_control_ops`, CDP (including `cdp_ops`, `session_routing`, `dynamic_domain_discovery`, and `batch_policy`), native controls and observability health. The blocker ring holds 1024 decisions process-wide. The live run cache holds up to 256 runs and 16 MiB of summaries per scope across at most 48 scopes, with a 1 MiB detail cap per run. `research_db` reports the persistent archive health and scoped counts. `data_ops` includes `trace_chain`, `event_graph`, `first_divergence`, `diff_runs` and `batch`. The response advertises tab readiness and focus, A/B outcomes, correlation IDs, observer diagnostics, network capture caps and body lifecycle, scriptlet mutation previews, generic media pipeline events, and expanded run event kinds. |

The flat `zeus_data` schema exposes event comparison and research management
under the same `full` and `confirm` permissions. `event_graph` traverses
retained events forward, in reverse, or both. Each edge reports its basis
and distinguishes direct, correlated, and ambiguous evidence.
`first_divergence` compares retained event sequences by structural signature
or sub-kind, or uses longest common subsequence alignment in `semantic`
mode. Semantic comparison uses at most 256 events per run and reports
unmatched events, the first gap and the first replacement. Condition
warnings flag known build or navigation mismatches, degraded captures, and
sequences truncated at the comparison limit.

The scoped SQLite registry provides `upsert_hypothesis` (also
`save_hypothesis`), `refute_hypothesis`, `list_hypotheses`,
`get_hypothesis`, `record_evidence`, and `list_evidence`. Evidence kinds
distinguish runtime observations, source facts, synthetic and live tests,
external sources, and inference. A refuted hypothesis requires
`force_reopen: true` to change status. `data_ops` matches the flat
`zeus_data` schema, and `research_db` reports `hypotheses_count` and
`evidence_count`. JSON bundles transfer the registry, and scoped SQL can
join `v_hypotheses` and `v_evidence` with runs and events.

Both experiment MCP schemas expose flat `transition_mode` and
`transition_script` properties. Rust enforces their permitted combinations.
Work and the owner MCP bridge store completed observations and page
experiments in `runs_store` first, with up to 1 MiB (1024 KiB) per run. The reply
includes `run_id` and is capped at 96 KiB. To meet that cap, the reply can
drop data consumption, long timer and buffer append rows. A shortened reply marks
`reply_truncated` and `full_detail_in_runs_store`. Use `zeus_data` with
`op: "get_run"` and that ID to retrieve the retained detail in up to 64 KiB
UTF-8 pages. The SQLite archive preserves run detail and expanded events
across restarts under the same scope. Captured body text is available
separately through its live scoped body ID.

`diff_runs` accepts `left_run_id`, `right_run_id` and an optional
`json_path` of up to 512 characters. Its 96-row cap covers changed values
and missing observations separately, including a distinct status for an
explicit path missing on both sides. Numeric changes report right-minus-left
`delta`. Default fields include UMP `backoff_time_ms`, retry diagnostics and
the network-failure count. Per-run completeness exposes observation degradation,
dropped counts and body-capture failure counts.

Observe and experiment body capture can drain outstanding matched responses
and CDP body reads for up to 1500 ms within the operation deadline.
`observer_diagnostics` reports `body_drain_waited_ms` and
`body_in_flight_at_end`. A timed-out body reports
`capture_deadline_exceeded` with the actual `drain_waited_ms` and a
`loading_finished` flag. Other body-capture failures use the evidence-based
[reason codes](NATIVE_DEVELOPER_AGENT_TARGET.md#current-source-status).

The three capture tools accept flat `cdp_max_total_buffer_bytes` (32 MiB default,
1?64 MiB), `cdp_max_resource_buffer_bytes` (8 MiB default, 256 KiB?16 MiB),
and `max_body_bytes` (2 MiB default, 4 KiB?4 MiB). A/B passes the plan limits
to every trial. The body store has a separate 16 MiB total budget. Network
buffer sizes only increase across overlapping leases. The last lease
release disables the domain.
Stored body metadata, inline captures and body failures report
`encoded_data_length`, `decoded_body_bytes` and `resource_lifecycle` from
request through body fetch. Missing measurements are null. Available protocol
or WebView2 errors include a numeric code and a credential-guarded message
of up to 256 characters. A/B trial failure details are available through
the linked trial run.

Timeline and trace read retained `adblock`, `bodies`, `jobs` and `runs`
rows. Adblock is scoped to the regular profile. Other layers are scoped to
the caller. `query_timeline` supports layer selection, time and substring
filters and sorts by epoch. Both accept exact `nav_id`, `request_id` and
`parent_run_id` filters, combined with AND, and expose available correlation
IDs directly on items. `trace_chain` requires at least one causal ID, searches
all layers and sorts by `(epoch_ms, event_id)`. It echoes the filters. Both
default to 50 items with a 200-item maximum, and report matched and returned
counts, byte-budget truncation and queried layers in `completeness`.

Blocker and CDP network events use a shared `event_id` sequence. Network
observation and reload collections retain up to 512 responses and 256 failures
before output and history limits apply. A network response row preserves
`started_epoch_ms`, `response_epoch_ms`, `finished_epoch_ms`, and
`encoded_data_length` when available, alongside its correlation IDs. The first
valid CDP timestamp/wall time pair anchors events without request metadata.
Response header offsets and `timing.requestTime` align response and finish
phases on the network service clock when available. Phases are monotonic per
request, and `completeness.network.timestamp_clamped_count`
counts timestamp clamps. Only clamped phases add `timestamp_adjustments`
entries with `field`, `raw_epoch_ms`, `clamped_epoch_ms`, and `reason`.
`observer_diagnostics` reports
`nav_id`, signed `clock_skew_ms` when the page clock sample is valid,
`observer_overhead_ms` and drop counts. The page clock sample can be integer
or floating-point. A missing or invalid sample yields null and collection
continues. Work and the owner MCP bridge preserve `degraded` and
`degraded_reasons` such as `zero_events_captured`, and surface structured
failures via `failure_stage` and `failure_reason` within the caller's live scope.
`zeus_capabilities` advertises these fields and the SPA and media lifecycle
capabilities. Captured body metadata carries
`nav_id` and `request_id`. Job rows expose IDs on their event payloads.
Both timeline operations expand saved run details into `network_response`,
`network_failure`, `scriptlet_trace`, `spa_transition`, `data_consumption`,
`buffer_append`, `media_pipeline`, and `long_timer` rows. Each child links to
its run and inherits available navigation and parent-run IDs. A `trace_chain`
query by `nav_id` can show the run header, captured body metadata, and the
network response, data consumption, buffer append, and playback sequence in
timestamp order, alongside long timers.
Expanded rows keep nullable occurrence time in `event_epoch_ms` and
`epoch_ms`, separate from the run's `collected_epoch_ms`. Whole JS
millisecond values remain exact when JSON encodes them as floats. Timeline
ordering falls back to collection time when `timestamp_source` is `missing`.
`v_events`, `event_graph`, and `first_divergence` expose both timestamps.
The graph uses observed times for timer-to-request windows.
Scriptlet trace rows distinguish `registered`, `invoked`, and `mutation`
for native adapter dispatch and the real host-selected filter program.
They carry per-document `execution_order`, `context_kind`, and applied
filter `rule_version`. Completed calls carry start and finish epoch
milliseconds and duration. Guard decisions carry `not_executed` with a
reason and absent timing. Invocation outcomes describe synchronous
evidence from watched property descriptors and existing mutation hooks.
Mutation rows can include bounded redacted `target`, `op`, previews,
and a structured `diff`. Work reads the top document's trace. Independent
protected buckets retain up to 32 registration or installation rows, 48
mutation or applied/changed invocation and handler rows, and 32 error or
failed rows. Each bucket has its own byte limit. The additive
`observation_certainty` field carries `observed`, `partial`, or `unknown`.
Partial and unknown outcomes aggregate alongside routine outcomes and use
no protected slots. Up to 64 groups carry `repeat_count`, `first_epoch_ms`,
and `last_epoch_ms`. Groups and up to 120 other recent rows share a 64 KiB base-row
budget that evicts tail rows first. Observe and experiment results expose
the evicted occurrence count and epoch span via
`scriptlet_trace_dropped` and `scriptlet_trace_dropped_range`.
Both report document-lifetime QA scriptlet observer cost in
`observer_diagnostics.scriptlet_observer_overhead`. The sample contains
`wrapper_calls`, `snapshot_calls`, `diff_calls`, `record_calls`,
`aggregated_hits`, `total_ms`, and `max_call_ms`. The exclusive buckets
`wrapper_ms`, `snapshot_ms`, `diff_ms`, and `record_ms` sum to `total_ms`.
Timing excludes delegated page, scriptlet, and callback execution.

QA-only generic filter instrumentation detects `hook_installed` (status
`installed`) through descriptor changes and preserves the installed function
or accessor identity. Installation rows report `hook_identity_preserved` or
`non_configurable_hook`. Directly observed calls that return opaque values
such as Promises emit `handler_executed` with `unknown`, `unobservable`,
and `async_promise_unobserved_non_interfering`. The original result is returned
without property reads, Promise reactions, or prototype changes. Native site
adapters retain their explicit traces. Routine group hits update counters and
span in place, with caller attribution and row formatting on the first hit.
The saved native stack getter is used only when the Error stack hooks are
safe. Other cases report unknown attribution.
Scriptlet traces, media lifecycle events and long timers expose up to eight
frames in `caller_stack`, with caller order, sanitized origin and pathname,
source coordinates, origin kind and a `wrapper` or `subject` role.
`primary_caller` is the first subject after filtering observer frames.
The legacy caller label remains available when supplemental stack data is
omitted by an export budget. Stack URLs omit credentials, queries and
fragments. Guarded captures report null stack fields.
A request chain includes scriptlet rows with an explicit
`request_id` or a unique match from the same capture. Ambiguous rows carry
`candidate_request_ids`. The generic `media_pipeline` probe
captures HTML audio/video and MSE transitions on instrumented documents.
Run headers project `navigation_kind` and `page_session_id`. Observed
same-document transitions or a positive `spa_nav_seq` on an existing
document yield `spa_transition`. A fresh reload reports `full_load`
unless a transition is observed in the new capture. SPA detection includes
Navigation API `currententrychange` (`trigger: "navigation_api"`), History
and URL changes. Same-path query changes set `query_changed: true` with query
values omitted. `media_pipeline.events` retains `playing`, `buffer_abort`,
and source closure events with `close_reason` when available. A `playing`
event from the pre-transition playback session is marked
`stale_pre_transition_session: true` and is excluded from
`first_playing_since_transition_ms` and `spa_transition_to_playing_ms`.
Both timings require a `playing` event from a new playback session.
`buffer_appends` separately samples `appendBuffer` with `byte_length`.
MSE events carry `media_source_id`, an `ownership_status`, and the bound
element's `media_instance_id` and `session_id` when observed. Ownership comes
from `srcObject` or a tracked object URL. An unbound source reports
`"unknown"` with null element and session IDs. Synchronous failures report
`outcome_status: "threw"`. `append_summary` reports counts, bytes, first
and last times, and MIME totals for successful calls.
`append_summary.by_session` includes the associated source and element IDs.
`media_pipeline.events` also carries Windows Native QA `media_lifecycle`
rows for source attachment, detachment, reinitialization, tracked URL
revocation, and source-buffer removal. Each row includes the dispatch
timestamp, observed element, source and session IDs, redacted before and after
state, changed fields, `causal_certainty`, `causal_basis`, and `status`.
Failed calls preserve the original exception and expose its sanitized name.
Unbound source operations have null element snapshots. Graph nodes keep the
causal fields, and `first_divergence` compares operation, status and causal
evidence alongside the existing structural fields. The document-start QA
observer captures its built-in references, including URL getters. Synthetic
ON/OFF fixtures compare page hook counts, media state, return values and
exception identity after the page replaces built-ins. The timer fixture
also compares timer IDs, cancellation and callback order and arguments.
Live WebView2 parity is pending.
`media_pipeline.dropped_range` spans evictions from both event lists, with
separate counts in `dropped` and `buffer_appends_dropped`. Network overflow
beyond 512 retained responses reports `dropped_responses` and
`dropped_responses_range` in `observer_diagnostics`.
`response_details_truncated` marks response rows shortened to meet the 1 MiB
capture budget while keeping their causal IDs.
Observe, experiment and CDP subscription receipts expose
`observer_diagnostics.cleanup_ok` and `cleanup_failures` for receiver,
navigation listener and experiment preload removal. Failures include up to
16 redacted `{target, hresult, message}` entries and add
`cleanup_unregister_failed` to `degraded_reasons`. An HRESULT is null for
a CDP failure with no transport HRESULT. Live WebView2 failure injection is
pending.
`runtime_diagnostics.data_consumptions` includes `xhr_binary` with
`byte_length`, Fetch `arrayBuffer()` calls, and `stream_read` with
`read_count`, `first_epoch_ms`, and `last_epoch_ms`. Fetch and stream
results are unobserved because the probe returns native Promises without
adding reactions. One retained response with the same origin and path and
overlapping timing yields `correlation_status: "confirmed"`, a
`request_id`, and a direct, high-confidence graph edge. Multiple matches
yield `"inferred"`, null `request_id`, and up to six candidate request IDs
with ambiguous graph edges. Missing or unmatched evidence yields
`"unknown"` with null request and candidate IDs.
`runtime_diagnostics.long_timers` retains up to 1000 timer rows,
pinning the first 128 per document and rotating the newest
872. `total_long_timers` counts observed timers and `dropped_long_timers`
counts evicted middle entries. `dropped_long_timers_range` spans their
scheduled epochs, or is null before any eviction. Each dropped range uses
`from_epoch_ms` and `to_epoch_ms`. Configured timer captures use the
requested `min_timer_ms` threshold. A `WeakMap` caches each
callback's first sanitized caller and stack. Capture windows and output limits still apply.
Each `timer_id` ties `scheduled_epoch_ms` and `caller` to a
`status` of `pending`, `fired`, or `cleared`. Fired timers record
`fired_epoch_ms` and `actual_delay_ms`. Cleared timers record
`cleared_epoch_ms`. Fired timers can retain up to eight synchronous fetch or
XHR send calls in `triggered_requests`, with method, redacted origin and path,
`epoch_ms`, and `t_ms`. Rows shortened by the combined request output budget
carry `triggered_requests_truncated`. The array stays attached to the expanded
`long_timer` row in `trace_chain`. `retry_summary` groups repeated network attempts by method
and redacted URL path. Media lifecycle rows can expose `media_instance_id`,
`playback_session_id`, `lifecycle_phase`, `state_diff`, and
`recreation_reason` to correlate element reuse with the SPA transition.
See the
[Native Developer Agent contract](NATIVE_DEVELOPER_AGENT_TARGET.md) for paging
and validation details.

## 2. §25 Exhaustive Capability Classification

| Domain | Capability | Status | Notes / Boundaries |
|---|---|---|---|
| **Network (§3)** | HTTP/HTTPS lifecycle, headers/bodies, timing phases, initiator, redirects, failure source, WS/SSE/SW/CORS/CSP | **Implemented & Exposed** | High-level via `zeus_page_cdp_observe` + `zeus_data` (2 MiB per body by default, configurable, with a 16 MiB store budget); low-level `Network` diagnostics and `Fetch` via `zeus_cdp`. Network lifecycle and cookie methods remain reserved |
| **Network (§3)** | Raw unredacted cookies / `Authorization` / `Set-Cookie` headers | **Intentionally Blocked / Redacted** | Preserves credential boundary on logged-in regular profiles |
| **Response Diff (§4)** | Raw vs modified JSON body comparison, JSON path projection, pagination | **Implemented & Exposed** | `zeus_data` (`get`, `diff`) + `eval_js` / `preload_script` |
| **JS Execution (§5)** | Execution contexts, globals, objects, breakpoints, Debugger, CPU Profiler, HeapProfiler, Wasm, SourceMaps, Workers | **Implemented & Exposed (via `zeus_cdp` + `eval_js`)** | `Debugger`, `Profiler`, `HeapProfiler`, `Runtime`, and allowed `Target` methods use runtime-reported support. Use `session_id` for attached targets and `discover_domains` to probe the session |
| **Data/Control Flow (§6)** | Dynamic value provenance / call graphs / selective tracing | **Partial (Composable via Primitives)** | AI can instrument properties/functions via `preload_script` + `eval_js` + `Debugger.*`; no dedicated whole-program taint engine |
| **DOM / Render / UI (§7)** | DOM, Shadow DOM, iframe, AX Tree, Computed Style, CSS rules, layout, screenshots, animations | **Implemented & Exposed** | High-level (`ax_snapshot`, `query_dom`, `screenshot`) + full `DOM.*`/`CSS.*`/`Accessibility.*`/`Animation.*`/`LayerTree.*` via `zeus_cdp` |
| **DOM / Render / UI (§7)** | Privileged Tauri/Svelte chrome DOM & IPC inspection | **Out of Boundary (Intentional)** | Content/page tools never cross into privileged browser chrome or arbitrary IPC |
| **Media (§8)** | `HTMLMediaElement`, MSE/SourceBuffer, `Media.*` CDP events, YouTube timeline, `media_role` classification | **Implemented & Exposed** | `zeus_page_experiment`, `zeus_page_cdp_observe`, `eval_js`, and `zeus_cdp` (`Media.enable` + `Media.playerEventsAdded`) |
| **Media (§8)** | Decrypted DRM/EME video frames or Widevine/PlayReady key internals | **Unavailable (Technical & Security Boundary)** | Protected by OS/CDM hardware pipeline; non-secret EME diagnostics remain observable |
| **Zeus Interventions (§11–12)** | Blocker rule provenance, `raw_mode`, independent network/scriptlet/cosmetic overrides, A/B/n runner | **Implemented & Exposed** | `adblock_trace`, `scriptlet_trace`, `zeus_native_control`, `zeus_ab_experiment` |
| **Body Analysis (Task 077 §7)** | Versioned UMP, ISO BMFF/fMP4, WebM/EBML, HLS, DASH, JSON and Protobuf wire summaries with opaque binary fallback | **Implemented & Exposed** | Body metadata reports framing counts and unparsed ranges. UMP timing paths remain available. HLS and DASH export structural counts without URIs or attribute values. |
| **Browser / OS Internals (Task 077 §11)** | Zeus and WebView2 descendant process metrics and native dispatch latency | **Implemented & Exposed** | `zeus_native_control(telemetry)` reports nullable main-process counters including threads and read/write I/O, up to 32 descendant rows, aggregate child metrics, and p50/p95/max/mean across retained spans. `zeus_data(sql)` reads scoped `native_telemetry` span rows. |
| **Browser / OS Internals (§9)** | System-wide ETW kernel traces, arbitrary Windows process/GPU VRAM counters, crash dumps | **Not Implemented (Architecture Extension)** | ETW is reported as `out_of_process_future_owner_os_layer`. |
| **Acquisition Limits (Task 077 §17)** | Machine-readable acquisition boundaries and alternative evidence | **Implemented & Exposed** | `zeus_capabilities.limits_and_boundaries` covers server internals, DRM/CDM, credentials and payments, live CDP support, ETW, unobserved Promises and opaque proxies, and bounded history. See [Acquisition limits](NATIVE_DEVELOPER_AGENT_TARGET.md#acquisition-limits). |
| **State & Time** | State snapshots, diffing, reload/navigation-resilient jobs, `Emulation.setVirtualTimePolicy` | **Implemented & Exposed** | `zeus_observe_job`, `zeus_data` (`save_snapshot`, `list_snapshots`, `get_snapshot`, `diff_snapshots`, `batch`, `diff_runs`, `trace_chain`, `event_graph`, `first_divergence`, `aggregate`), `zeus_probes` (`probe_name` / `probe_names` and `probe_params`, versioned bundles and per-run history), experiment `steps` (1–16 sequential actions), and `zeus_cdp` (`batch`, `inspect_targets`, `runtime_metrics`, `Emulation.*`) |
| **AI Research Management (§13)** | Resumable hypotheses, typed evidence, explicit reopening of refuted hypotheses | **Implemented & Exposed** | Scoped SQLite, flat `zeus_data` operations, scoped views and JSON bundles |
| **External Server State (§25.9)** | YouTube / remote server-side internal scoring, A/B flags, CDN origin logic | **Out of Observation Boundary** | Only observable indirectly through client-visible requests/responses |
| **OS Shell / Filesystem via MCP** | Arbitrary local file read/write or shell execution from external MCP | **Intentionally Excluded** | Owner MCP bridge strictly exposes browser diagnostic/control tools only |

## 3. Research infrastructure waves

| Wave | Windows Native QA source surface | Scope and evidence |
|---|---|---|
| 1 | SQLite archive, read-only SQL, saved queries, stable body and job IDs, cursor paging, pin/checksum columns, snapshots and diffs, JSON/JSONL exchange and busy-write recovery | Profile and Work/owner-scoped data. Captured-body blobs reuse their body IDs. Committed rows survive restart. Queued writes are process-local. Live WebView2 continuity remains to be qualified. |
| 2 | Root and attached CDP sessions, dynamic domain discovery, frame and target inspection | Runtime-reported support and per-event session attribution. Live multi-context verification remains pending. |
| 3 | Unified archived event graph and `first_divergence` | Distinguishes direct, correlated, and ambiguous edges. Supports positional signatures and sub-kinds plus semantic sequence alignment. Reports capture completeness and comparison condition warnings. Both `first_divergence` and `diff_runs` report differing known build IDs. |
| 4 | Real generated filter program and native adapter scriptlet traces | Registration, invocation, guard skips, mutation evidence, generic hook installation and later execution, execution order, timing and rule version. Capture remains bounded and redacted. The Windows registration trace reports pending removals, sanitized HRESULT errors and stale registrations. Refresh acknowledgement waits for stale registration cleanup. |
| 5 | Versioned probe presets, composition, parameter overrides, bundles and execution history | Scoped preset visibility and execution history in memory and the SQLite `probes` layer when available. |
| 6 | A/B/n experiments with pause/resume, seeded random order, Cartesian sweeps and adaptive stopping | Live status and persistent archives linked to trial runs. Pause waits between trials after restoration. |
| 7 | Native self-profiling, process counters, dispatch spans and SQLite timeline rows | Windows QA only. A process-wide 512-span ring reports scoped distributions and recent rows. The telemetry operation samples process counters, and capabilities reports running-build provenance and ring health. Runs capture provenance, and `v_runs` exposes build IDs and commits. Scoped events are queryable with `WHERE layer = 'native_telemetry'` in `v_events`. |

See the [self-profiling contract](NATIVE_DEVELOPER_AGENT_TARGET.md#native-self-profiling)
for the counter, duration and scope semantics.

## 4. Pre-Release & Future Roadmap
- **Local Action-Sequence Caching + AI Self-Healing** (Stagehand-inspired, paired with `zeus_ab_experiment`).
- **Pre-Release Final Audit** (deduplicating shared Work vs Owner MCP dispatch, replacing hand-rolled hotspots, verifying zero QA code compiles into public Release builds, and Release binary profiling).

### Task 079 action results

- `wait_for_condition` requires full diagnostics and browser control, including in a batch. Replies distinguish a match, a deadline with no match, a JS failure and navigation interruption.
- `screenshot` reports MIME, image bytes, pixel dimensions when known and a typed failure when refused or unsuccessful. Oversized inline images and all batch images use scoped `get_blob` paging.
- Page actions report `duration_ms` and `completed_epoch_ms`. Batch steps report their own duration.

## Async evidence

| Capability | Source coverage |
| --- | --- |
| Flat async capture options | `capture_async_causality` and `min_timer_ms` on `zeus_page_cdp_observe`, `zeus_page_experiment` and `zeus_observe_job` in Windows Native QA. |
| Native async stack ancestry | Depth 16 with one Debugger enable/depth recovery attempt for eligible failures. Up to 2,048 structurally unique segments are persisted, with inline retained, deduplicated, dropped and truncated diagnostics. |
| Timer collection | `min_timer_ms` accepts 0 through 60000 and defaults to 250. Configured timeouts and intervals include cancellation and explicit overflow counts. |
| Page callback lifecycle | Opt-in timer, rAF, microtask, local MessageChannel and document-start listener evidence. A 32,768-row transient queue drains in acknowledged batches of up to 4,096 rows and 1 MiB of event JSON. Queue depth, rate, dwell, batch sizes and RPC latency accompany separate `capture_completed` and `lossless` flags. SQLite persists page and CDP rows in one transaction per settled run or job segment and offers cursor paging by ID. |
| Direct operation and listener evidence | Callback context links to synchronous media/MSE, fetch/XHR, selected DOM mutations and scriptlet calls. Long-lived registrations and their direct parents have a separate 2,048-row registry. Listener rows retain separate registration and explicit dispatch origins, both accessible through indexed reverse traversal. |
| Direct graph traversal | Scope and run indexes resolve parents and children beyond the chronological neighborhood. Explicit seed traversal with correlations disabled uses indexed lookups throughout. |
| Evidence certainty | Explicit native links are confirmed and observed page callback links are direct. Time-window timer matches are inferred. Missing parents and unresolved CDP stack continuations remain unknown. |

Task 085 exercises more than 33,000 observed events in a neutral Node VM and
a 21,004-row SQLite reverse graph across two transactional flushes. Live
WebView2 capture rate, setup recovery and cleanup still require qualification.
