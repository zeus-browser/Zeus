const assert = require("node:assert/strict");
const { spawnSync } = require("node:child_process");
const { readFileSync } = require("node:fs");
const { join } = require("node:path");
const { test } = require("node:test");
const { MessageChannel, MessagePort } = require("node:worker_threads");
const { runInNewContext } = require("node:vm");

const rustSource = readFileSync(join(__dirname, "zeus_developer_telemetry.rs"), "utf8");
const preload = rustSource.split('const YOUTUBE_TIMELINE_PRELOAD: &str = r#"')[1].split('"#;')[0];

function installProbe(overrides = {}, contextKind = "top_frame", observed = true, documentStart = "") {
    let now = 0;
    let nextTimer = 0;
    const timers = new Map();
    const listeners = new Map();
    class MediaElement {
        localName = "video";
        buffered = { length: 0 };
    }
    const page = {
        URL,
        TextEncoder,
        EventTarget,
        HTMLMediaElement: MediaElement,
        location: new URL("https://example.test/start"),
        performance: { now: () => now, timeOrigin: 1000 },
        document: { addEventListener: (name, fn) => listeners.set(name, fn) },
        addEventListener() {},
        setInterval() {},
        setTimeout(callback, delay, ...args) {
            timers.set(++nextTimer, () => callback.apply(this, args));
            return nextTimer;
        },
        clearTimeout(id) { timers.delete(Number(id)); },
        ...overrides,
    };
    page.window = page;
    if (contextKind === "unknown") {
        page.window = new Proxy(page, {
            get(target, key) {
                if (key === "top") throw new Error("cross-origin");
                return Reflect.get(target, key);
            },
        });
    } else {
        page.top = contextKind === "subframe" ? {} : page;
    }
    page.history = { pushState: (_, __, url) => { page.location = new URL(url, page.location); } };
    if (documentStart) runInNewContext(documentStart, page);
    if (observed) runInNewContext(preload, page);
    return {
        page,
        at: (time) => { now = time; },
        media: (type, target) => listeners.get(type)?.({ isTrusted: true, target }),
        fire: (id) => timers.get(id)?.(),
    };
}

test("scriptlet trace assigns document order and frame context and validates timing metadata", () => {
    for (const kind of ["top_frame", "subframe", "unknown"]) {
        const { page } = installProbe({}, kind);
        const trace = page.__zeusQaScriptletTrace;
        trace.record({ scriptlet: "sample", phase: "invalid" });
        trace.record({
            scriptlet: "sample", phase: "registered", status: "registered", rule_version: 9,
            execution_order: 123, context_kind: "ignored",
        });
        trace.record({
            scriptlet: "sample", phase: "invoked", status: "no_change", rule_version: 0,
            started_epoch_ms: 0, finished_epoch_ms: -1, duration_ms: 0.5,
        });
        const [registered, invoked] = trace.events;
        assert.equal(trace.events.length, 2);
        assert.equal(registered.execution_order, 1);
        assert.equal(invoked.execution_order, 2);
        assert.equal(registered.context_kind, kind);
        assert.equal(invoked.context_kind, kind);
        assert.equal(registered.rule_version, 9);
        assert.equal(invoked.rule_version, null);
        assert.equal(invoked.started_epoch_ms, 0);
        assert.equal(invoked.finished_epoch_ms, null);
        assert.equal(invoked.duration_ms, null);
    }
});

test("scriptlet trace pins important events, coalesces routine hits and reports exact overflow", () => {
    let now = 0;
    const { page } = installProbe({ performance: { now: () => ++now, timeOrigin: 1000 } });
    runInNewContext(String.raw`
        function pageCaller() {
            const trace = window.__zeusQaScriptletTrace;
            let epoch = 1000;
            function __qaRecord(entry) { trace.record({ scriptlet: "sample", epoch_ms: ++epoch, ...entry }); }
            const __qaWrapParse = new Proxy(__qaRecord, {
                apply(fn, receiver, args) { return Reflect.apply(fn, receiver, args); }
            });
            __qaWrapParse({ phase: "registered", status: "registered" });
            __qaWrapParse({ phase: "hook_installed", status: "installed" });
            __qaWrapParse({ phase: "handler_executed", status: "applied", changed_count: 1 });
            for (let i = 0; i < 500; i++) {
                __qaWrapParse({ phase: "handler_executed", status: "no_change", target: "JSON.parse" });
            }
            for (let i = 0; i < 200; i++) __qaWrapParse({ phase: "started", target: "distinct-" + i });
        }
        pageCaller();
    `, page);
    const trace = page.__zeusQaScriptletTrace;
    const events = Array.from(trace.events);
    assert.deepEqual(events.slice(0, 3).map(row => [row.phase, row.status]), [
        ["registered", "registered"], ["hook_installed", "installed"], ["handler_executed", "applied"],
    ]);
    assert.equal(events[2].changed_count, 1);
    const routine = events.filter(row => row.status === "no_change");
    assert.equal(routine.length, 1);
    assert.equal(routine[0].repeat_count, 500);
    assert.equal(routine[0].first_epoch_ms, 1004);
    assert.equal(routine[0].last_epoch_ms, 1503);
    assert.ok(trace.dropped > 0);
    assert.equal(trace.dropped + events.length + 499, 703);
    const lost = Array.from({ length: 200 }, (_, i) => 1504 + i)
        .filter(epoch => !events.some(row => row.epoch_ms === epoch));
    assert.deepEqual({ ...trace.droppedRange }, { from_epoch_ms: lost[0], to_epoch_ms: lost.at(-1) });
    assert.equal(JSON.stringify(trace.summary.events), JSON.stringify(trace.events));
    const routineAndTail = events.filter(row => row.status === "no_change" ||
        (row.phase === "started" && row.epoch_ms >= 1534));
    const baseRows = routineAndTail.map(({ caller_stack, caller_stack_hash, primary_caller, ...base }) => base);
    assert.ok(Buffer.byteLength(JSON.stringify(baseRows)) <= 64 * 1024);
    const inlineRows = routineAndTail.map(({ caller_stack_hash, primary_caller, ...row }) => row);
    assert.ok(Buffer.byteLength(JSON.stringify(inlineRows)) <= 84 * 1024);
    assert.ok(events.every(row => row.caller_source === "page_or_scriptlet" && /^pageCaller:/.test(row.caller)), JSON.stringify(events[0]));
});

test("routine bucket eviction counts occurrences and spans out-of-order events", () => {
    const { page } = installProbe();
    const trace = page.__zeusQaScriptletTrace;
    trace.record({ phase: "invoked", status: "no_change", target: "first", epoch_ms: 1400 });
    trace.record({ phase: "invoked", status: "no_change", target: "first", epoch_ms: 1200 });
    assert.equal(trace.droppedRange, null);
    for (let i = 0; i < 64; i++) {
        trace.record({ phase: "invoked", status: "no_change", target: "bucket-" + i, epoch_ms: 1250 + i });
    }
    assert.equal(trace.events.length, 64);
    assert.equal(trace.dropped, 2);
    assert.equal(trace.summary.dropped_events_count, 1);
    assert.deepEqual({ ...trace.droppedRange }, { from_epoch_ms: 1200, to_epoch_ms: 1400 });
});

test("scriptlet init survives overflow with lossless caller stack references", () => {
    const { page } = installProbe();
    runInNewContext(`
        const trace = window.__zeusQaScriptletTrace;
        trace.record({ scriptlet: "fixture", phase: "registered" });
        trace.record({ scriptlet: "fixture", phase: "hook_installed" });
        function recordFromPage(depth, i) {
            if (depth) return recordFromPage(depth - 1, i);
            trace.record({ scriptlet: "fixture", phase: "started", target: "init-" + i });
        }
        for (let i = 0; i < 240; i++) recordFromPage(5, i);
    `, page, { filename: "https://example.test/scriptlet-fixture.js" });
    const summary = page.__zeusQaScriptletTrace.summary;
    const rows = Array.from(summary.events);
    assert.deepEqual(rows.slice(0, 2).map(row => row.phase), ["registered", "hook_installed"]);
    assert.equal(summary.init_events_preserved, 32);
    assert.equal(summary.dropped_events_count, 242 - rows.length);
    assert.ok(summary.dropped_events_count > 0);
    assert.equal(summary.truncated_fields_count, 0);
    assert.deepEqual(Array.from(summary.omitted_fields), []);
    const pool = page.__zeusQaCallerStacks.snapshot();
    const stacks = new Map(Array.from(pool.stacks, entry => [entry.stack_hash, entry]));
    const attributed = rows.filter(row => row.caller_source === "page_or_scriptlet");
    assert.ok(attributed.some(row => row.caller_stack === null));
    for (const row of attributed) {
        assert.match(row.caller_stack_hash, /^stk_[0-9a-f]{16}$/);
        assert.ok(row.primary_caller);
        const entry = stacks.get(row.caller_stack_hash);
        assert.ok(entry);
        assert.equal(entry.frame_count, entry.frames.length);
        if (row.caller_stack) assert.equal(JSON.stringify(row.caller_stack), JSON.stringify(entry.frames));
    }
});

test("uncertain floods leave all protected scriptlet slots intact and report observer overhead", () => {
    let now = 0;
    const { page } = installProbe({ performance: { now: () => ++now / 8, timeOrigin: 1000 } });
    const trace = page.__zeusQaScriptletTrace;
    const expected = [];
    const record = (phase, status, target, epoch_ms, details) =>
        trace.record({ scriptlet: "fixture", phase, status, target, epoch_ms, ...details });
    const protect = (phase, status, i, changed_count) => {
        const target = phase + "-" + i;
        record(phase, status, target, 1000 + i, { changed_count });
        expected.push([phase, status ?? "applied", target, 1000 + i, changed_count ?? null, "observed"]);
    };
    for (let i = 0; i < 300; i++) {
        if (i < 32) protect(i % 2 ? "registered" : "hook_installed", i % 2 ? "registered" : "installed", i);
        if (i < 48) protect(["handler_executed", "invoked", "mutation"][i % 3], i % 3 === 1 ? undefined : "applied", i, 1);
        if (i < 32) protect(i % 2 ? "error" : "started", "failed", i);
        for (const status of ["partial", "unknown"]) {
            record("handler_executed", status, "routine", 2000 + i, { changed_count: 1 });
            if (i < 40) record("mutation", status, "overflow-" + i, 3000 + i);
        }
    }
    for (const [scope, reason] of [["argument", "limited"], ["return_value", "limited"], ["argument", "other"]]) {
        record("handler_executed", "partial", "scoped", 4000, {
            observation_scope: scope, observability_reason: reason,
        });
    }
    const rows = Array.from(trace.events);
    const protectedRows = rows.filter(row => row.observation_certainty === "observed");
    assert.deepEqual(protectedRows.map(row => [
        row.phase, row.status, row.target, row.epoch_ms, row.changed_count, row.observation_certainty,
    ]), expected);
    for (const status of ["partial", "unknown"]) {
        const [row, ...duplicates] = rows.filter(row => row.target === "routine" && row.status === status);
        assert.equal(duplicates.length, 0);
        assert.equal(row.repeat_count, 300);
        assert.equal(row.first_epoch_ms, 2000);
        assert.equal(row.last_epoch_ms, 2299);
        assert.equal(row.observation_certainty, status);
    }
    assert.equal(rows.filter(row => row.target === "scoped").length, 3);
    assert.equal(rows.filter(row => row.repeat_count !== undefined).length, 64);
    assert.equal(trace.dropped, 21);
    assert.deepEqual({ ...trace.droppedRange }, { from_epoch_ms: 3000, to_epoch_ms: 3010 });
    trace.diffValues({ value: 1 }, { value: 2 });
    const overhead = trace.overhead;
    assert.equal(overhead.record_calls, 795);
    assert.equal(overhead.aggregated_hits, 598);
    assert.equal(overhead.diff_calls, 1);
    assert.equal(overhead.snapshot_calls, 2);
    assert.equal(overhead.record_ms, 795 / 4);
    assert.equal(overhead.diff_ms, 1 / 8);
    assert.equal(overhead.snapshot_ms, 2 / 8);
    assert.equal(overhead.wrapper_calls, 1);
    assert.equal(overhead.total_ms, 795 / 4 + 4 / 8);
    assert.equal(overhead.max_call_ms, 1 / 4);

    // Exhaust the change byte budget without evicting either of the other protected buckets.
    const isInitOrError = row => row.observation_certainty === "observed" && (
        row.phase === "registered" || row.phase === "hook_installed" || row.status === "failed"
    );
    const diff = Array.from({ length: 24 }, (_, i) => ({
        path: "$.field" + i, op: "replace",
        before: { type: "string", preview: "a".repeat(80) },
        after: { type: "string", preview: "b".repeat(80) },
    }));
    for (let i = 0; i < 48; i++) record("mutation", "applied", "wide-" + i, 5000 + i, { diff });
    const afterOverflow = Array.from(trace.events);
    assert.deepEqual(afterOverflow.filter(isInitOrError), protectedRows.filter(isInitOrError));
    assert.ok(afterOverflow.some(row => row.target === "wide-47"));
    assert.ok(afterOverflow.filter(row => row.target?.startsWith("wide-")).length < 48);
});

test("caller attribution distinguishes filtered frames from unavailable frames", () => {
    const { page } = installProbe();
    runInNewContext(`
        function __qaProgram(target, forward) {
            function __qaInvoke() {
                window.__zeusQaScriptletTrace.record({ scriptlet: "sample", target, phase: "registered" });
            }
            if (forward) {
                new Proxy(__qaInvoke, {
                    apply(fn, receiver, args) { return Reflect.apply(fn, receiver, args); }
                })();
            } else {
                __qaInvoke();
            }
        }
        __qaProgram("filtered");
        __qaProgram("wrapper-only", true);
        Error.stackTraceLimit = 0;
        __qaProgram("unavailable");
    `, page);
    const [filtered, wrapper, unknown] = page.__zeusQaScriptletTrace.events;
    assert.equal(filtered.caller, null);
    assert.equal(filtered.caller_source, "observer_filtered_out");
    assert.equal(filtered.caller_stack, null);
    assert.equal(filtered.primary_caller, null);
    assert.match(wrapper.caller, /^Object\.apply:\d+:\d+$/);
    assert.equal(wrapper.caller_source, "page_or_scriptlet");
    assert.equal(wrapper.caller_stack.length, 1);
    assert.equal(wrapper.caller_stack[0].role, "wrapper");
    assert.equal(wrapper.primary_caller, null);
    assert.equal(unknown.caller, null);
    assert.equal(unknown.caller_source, "unknown");
    assert.equal(unknown.caller_stack, null);
    assert.equal(unknown.primary_caller, null);
});

test("observer ON and OFF never invoke page-defined stack getters", () => {
    for (const [owner, key] of [
        ["Error", "prepareStackTrace"], ["Error", "stackTraceLimit"], ["Error.prototype", "stack"],
        ["Function.prototype", "prepareStackTrace"], ["Function.prototype", "stackTraceLimit"],
        ["Error.prototype", "name"], ["Error.prototype", "message"],
    ]) {
        const run = observed => {
            const { page } = installProbe({}, "subframe", observed);
            const calls = runInNewContext(`
                let calls = 0;
                Object.defineProperty(${owner}, "${key}", {
                    configurable: true, get() { calls++; return undefined; }
                });
                window.__zeusQaScriptletTrace?.record({ scriptlet: "sample", phase: "registered" });
                calls;
            `, page);
            if (observed) {
                const [row] = page.__zeusQaScriptletTrace.events;
                assert.equal(row.caller, null);
                assert.equal(row.caller_source, "unknown");
            }
            return calls;
        };
        assert.deepEqual([run(false), run(true)], [0, 0], owner + "." + key);
    }
});

const countStackCaptures = `
    window.stackCaptures = 0;
    Error = new Proxy(Error, {
        construct(native, args, newTarget) {
            stackCaptures++;
            return Reflect.construct(native, args, newTarget);
        },
    });
`;

test("observer aggregates a 5,000-hit burst without repeated stack, preview or row work", () => {
    const run = observed => {
        const { page } = installProbe({ performance }, "subframe", observed, countStackCaptures);
        const workload = runInNewContext(`
            const trace = window.__zeusQaScriptletTrace;
            let value = 0, previewReads = 0, diffReads = 0, freezes = 0;
            const freeze = Object.freeze;
            Object.freeze = object => { freezes++; return freeze(object); };
            const initialCaptures = stackCaptures;
            const entry = {
                scriptlet: "sample", phase: "handler_executed", target: "work",
                get before_preview() { previewReads++; return "same"; },
                get after_preview() { previewReads++; return "same"; },
                get diff() { diffReads++; return undefined; },
            };
            for (let i = 0; i < 5000; i++) {
                value += i;
                entry.status = i % 2 ? "unknown" : "no_change";
                entry.epoch_ms = 6000 - i;
                trace?.record(entry);
            }
            ({ value, previewReads, diffReads, freezes, captures: stackCaptures - initialCaptures });
        `, page);
        return { workload, trace: page.__zeusQaScriptletTrace };
    };
    const off = run(false);
    const on = run(true);
    assert.equal(on.workload.value, off.workload.value);
    assert.equal(off.workload.captures, 0);
    assert.equal(on.workload.captures, 2);
    assert.equal(on.workload.previewReads, 4);
    assert.equal(on.workload.diffReads, 2);
    assert.equal(on.workload.freezes, off.workload.freezes);
    assert.equal(on.workload.freezes, 0);
    assert.deepEqual(Array.from(on.trace.events, row =>
        [row.status, row.repeat_count, row.first_epoch_ms, row.last_epoch_ms]), [
        ["unknown", 2500, 1001, 5999], ["no_change", 2500, 1002, 6000],
    ]);
    assert.equal(on.trace.overhead.aggregated_hits, 4998);
    assert.equal(on.trace.overhead.record_calls, 5000);
    assert.ok(on.trace.overhead.record_ms > 0);
    assert.equal(on.trace.dropped, 0);
});

if (process.env.ZEUS_TEST_GENERATED_SCRIPTLETS) {
    test("the actual blocker dispatch records matched calls without changing behavior", () => {
        const generated = readFileSync(process.env.ZEUS_TEST_GENERATED_SCRIPTLETS, "utf8");
        const original = readFileSync(process.env.ZEUS_TEST_ORIGINAL_SCRIPTLETS, "utf8");
        const paused = readFileSync(process.env.ZEUS_TEST_PAUSED_SCRIPTLETS, "utf8");
        function run(source, url, contextKind) {
            let getterCalls = 0;
            let now = 0;
            const { page } = installProbe({
                location: new URL(url),
                performance: { now: () => ++now, timeOrigin: 1000 },
                DOMParser: class DOMParser {},
            }, contextKind);
            // Node's contextified global can swallow an accessor's exception.
            // A separate WindowProxy stand-in preserves ordinary JS throws.
            page.window = new Proxy(page, {});
            if (contextKind !== "subframe") page.top = page.window;
            Object.defineProperty(page, "qaFailed", {
                get() { getterCalls++; throw new Error("fixture"); },
            });
            Object.defineProperty(page, "qaUnchanged", { value: false });
            runInNewContext(source, page);
            return {
                effects: [page.qaApplied, page.qaUnchanged, getterCalls, page.qaOther],
                events: Array.from(page.__zeusQaScriptletTrace.events),
            };
        }
        const url = "https://www.amazon.com/unrelated";
        const { effects, events } = run(generated, url);
        assert.deepEqual(effects, [true, false, 1, undefined]);
        assert.deepEqual(effects, run(original, url).effects);
        assert.deepEqual(events.map(row => row.execution_order), events.map((_, i) => i + 1));
        assert.ok(events.every(row => row.rule_version === 42 && row.context_kind === "top_frame"));
        const calls = events.filter(row => row.scriptlet === "zephiumSetConstant");
        assert.deepEqual(calls.filter(row => row.phase !== "handler_executed").map(row => [row.phase, row.status]), [
            ["registered", "registered"], ["hook_installed", "installed"], ["invoked", "applied"],
            ["invoked", "failed"], ["invoked", "no_change"],
        ]);
        for (const row of calls.filter(row => row.phase === "invoked")) {
            assert.ok(row.started_epoch_ms >= 1000);
            assert.ok(row.finished_epoch_ms > row.started_epoch_ms);
            assert.equal(row.duration_ms, row.finished_epoch_ms - row.started_epoch_ms);
        }
        assert.ok(events.some(row => row.scriptlet === "prime" && row.phase === "invoked" &&
            row.status === "not_executed" && row.reason === "host_or_route_guard"));
        const prime = run(generated, "https://www.amazon.com/gp/video/detail");
        assert.ok(prime.events.some(row => row.scriptlet === "prime" && row.phase === "invoked" &&
            row.status === "applied" && row.duration_ms > 0));
        const recording = run(generated, "https://www.twitch.tv/videos/42");
        assert.ok(recording.events.some(row => row.scriptlet === "twitch" && row.phase === "invoked" &&
            row.status === "not_executed" && row.reason === "adapter_entry_guard"));
        const noMatch = run(generated, "https://unmatched.test/");
        assert.ok(noMatch.events.some(row => row.scriptlet === "filter_scriptlets" &&
            row.status === "not_executed" && row.reason === "no_matching_filter_calls"));
        const child = run(generated, url, "subframe");
        assert.deepEqual(child.effects, effects);
        assert.ok(child.events.every(row => row.context_kind === "subframe"));
        const blocked = run(paused, url);
        assert.deepEqual(blocked.effects, [undefined, false, 0, undefined]);
        assert.ok(blocked.events.some(row => row.scriptlet === "filter_scriptlets" &&
            row.status === "not_executed" && row.reason === "pause_gate"));
    });
}

test("scriptlet diffs compare primitive values and trusted argument snapshots", () => {
    const { page } = installProbe();
    const trace = page.__zeusQaScriptletTrace;
    const before = trace.snapshotArguments(true, "same", 1);
    const after = trace.snapshotArguments(false, "same", 2, null);
    const result = trace.compareSnapshots(before, after, "arg", 2);
    assert.equal(result.status, "applied");
    assert.equal(result.changed_count, 3);
    assert.equal(result.diff_truncated, true);
    assert.deepEqual(Array.from(result.diff, row => [row.path, row.op, row.after.preview]), [
        ["arg[0]", "replace", "false"], ["arg[2]", "replace", "2"],
    ]);
    const shorter = trace.compareSnapshots(after, before, "arg");
    assert.equal(shorter.diff.at(-1).op, "remove");
    assert.equal(trace.compareSnapshots(before, before).status, "no_change");
    assert.equal(trace.diffValues(1, 2).diff[0].after.preview, "2");

    const many = trace.snapshotArguments(...Array(97).fill(1));
    const limited = trace.compareSnapshots(many, trace.snapshotArguments(...Array(97).fill(1)));
    assert.equal(limited.status, "partial");
    assert.equal(limited.reason, "entry_limit_reached");
    assert.equal(limited.diff_truncated, true);
});

test("scriptlet recordDiff redacts previews and reports opaque objects without accessing them", () => {
    const { page } = installProbe();
    const trace = page.__zeusQaScriptletTrace;
    trace.recordDiff("sample", "authToken", "set", "opaque", "replacement", {
        request_url_hint: "https://user:pass@example.test/api?token=private#frag",
        request_method: "m-search",
        request_id: "42.1",
        reason: "payload changed",
    });
    const [row] = trace.events;
    assert.equal(row.phase, "mutation");
    assert.equal(row.status, "applied");
    assert.equal(row.request_url_hint, "https://example.test/api");
    assert.equal(row.request_method, "M-SEARCH");
    assert.equal(row.request_id, "42.1");
    assert.equal(row.reason, "payload changed");
    assert.equal(row.diff[0].path, "$");
    assert.equal(row.diff[0].before.preview, "[redacted]");
    assert.equal(row.diff[0].after.preview, "[redacted]");

    let accessed = 0;
    const accessor = { get dangerous() { accessed++; } };
    trace.recordDiff("sample", "player", "patch", {}, accessor);
    assert.equal(trace.events.at(-1).status, "unknown");
    assert.equal(trace.events.at(-1).observability_reason, "proxy_or_exotic_unobservable");
    assert.equal(trace.events.at(-1).changed_count, null);
    assert.equal(accessed, 0);
});

test("overhead excludes delegated page time and charges nested observer work once", () => {
    const { page, at } = installProbe();
    const trace = page.__zeusQaScriptletTrace;
    trace.measure("wrapper", () => {
        at(3);
        trace.measure("snapshot", () => at(7));
        trace.delegate(() => {
            at(50);
            trace.measure("wrapper", () => at(52));
            at(60);
        }, undefined, []);
        trace.measure("record", () => at(65));
        trace.measure("diff", () => at(72));
        at(73);
    });
    assert.deepEqual({ ...trace.overhead }, {
        wrapper_calls: 3, snapshot_calls: 1, diff_calls: 1, record_calls: 1,
        aggregated_hits: 0, wrapper_ms: 6, snapshot_ms: 4, diff_ms: 7, record_ms: 5,
        total_ms: 22, max_call_ms: 20,
    });
});

test("legacy scriptlet wrappers emit structured preview diffs and forward explicit metadata", () => {
    const { page } = installProbe();
    const source = readFileSync(join(__dirname, "../../host/scriptlet_source.rs"), "utf8");
    const wrappers = source.split('let trace_fn = r#"')[1].split('"#;')[0];
    runInNewContext("const __qaVersion = 42;\n" + wrappers + String.raw`
        __zt("sample", "error", "execution_failed");
        __ztMutation("sample", "player", "set", "waiting", "ready");
        __ztMutation("sample", "player", "set", "ready", "ready");
        __ztMutation("sample", "player", "set", "ready", "ready", {
            status: "skipped", diff: [], diff_truncated: false, changed_count: 0,
            request_url_hint: "https://example.test/api", request_method: "get", request_id: "1.2", reason: "sample"
        });
    `, page);
    const [failed, applied, noChange, skipped] = page.__zeusQaScriptletTrace.events;
    assert.equal(failed.status, "failed");
    assert.equal(applied.status, "applied");
    assert.deepEqual(JSON.parse(JSON.stringify(applied.diff)), [{
        path: "player", op: "replace",
        before: { type: "preview", preview: "waiting" },
        after: { type: "preview", preview: "ready" },
    }]);
    assert.equal(applied.changed_count, 1);
    assert.equal(noChange.status, "no_change");
    assert.equal(noChange.changed_count, 0);
    assert.equal(noChange.diff.length, 0);
    assert.equal(skipped.status, "skipped");
    assert.equal(skipped.request_url_hint, "https://example.test/api");
    assert.equal(skipped.request_method, "GET");
    assert.equal(skipped.request_id, "1.2");
    assert.equal(skipped.reason, "sample");
});

test("observer ON and OFF preserve Proxy, accessor and Promise behavior", () => {
    const scriptletSource = readFileSync(join(__dirname, "../../host/scriptlet_source.rs"), "utf8");
    const wrappers = scriptletSource.split('let trace_fn = r#"')[1].split('"#;')[0];
    const program = String.raw`
        const counts = { get: 0, has: 0, ownKeys: 0, getOwnPropertyDescriptor: 0, getPrototypeOf: 0 };
        const traps = {};
        for (const name of Object.keys(counts)) traps[name] = (...args) => {
            counts[name]++;
            return Reflect[name](...args);
        };
        const proxy = new Proxy({ value: 5 }, traps);
        const revoked = Proxy.revocable([], traps);
        revoked.revoke();
        let getterReads = 0, setterWrites = 0, stackReads = 0, speciesReads = 0;
        const accessor = { get value() { getterReads++; return 7; }, set value(_) { setterWrites++; } };
        Object.defineProperty(Error, "prepareStackTrace", {
            configurable: true,
            get() { stackReads++; return undefined; }
        });
        Object.defineProperty(Promise, Symbol.species, {
            configurable: true,
            get() { speciesReads++; return Promise; }
        });
        const reason = { label: "rejected" };
        const thrown = { label: "callback" };
        const asyncReturn = async reject => { if (reject) throw reason; return 23; };
        let returned;
        registerHook("fixture", () => {
            window.sample = (value, options) => {
                if (options === "async") return returned = asyncReturn(value);
                if (options === "unhandled") return returned = asyncReturn(true);
                if (options === "throw") throw thrown;
                return value;
            };
            window.fetch = (input, options) => options;
        }, "sample");
        window.behavior = (async () => {
            const unhandled = sample(true, "unhandled");
            const unhandledIdentity = unhandled === returned;
            const late = registerHook("direct_async", () => returned = asyncReturn(true));
            const lateIdentity = late === returned;
            window.handleLate = () => late.catch(error => error === reason);
            const one = sample(true, "async");
            const oneIdentity = one === returned;
            const two = sample(true, "async");
            const twoIdentity = two === returned;
            const resolved = sample(false, "async");
            const resolvedIdentity = resolved === returned;
            const awaitOnly = sample(false, "async");
            const awaitIdentity = awaitOnly === returned;
            const forwarded = sample(true, "async").then(() => "unexpected");
            const callbackError = resolved.then(() => { throw thrown; });
            window.expectedRejections = [unhandled, forwarded, callbackError, late];
            const sequence = [];
            const value = resolved.then(value => { sequence.push("then"); return value; });
            queueMicrotask(() => sequence.push("microtask"));
            const proxyIdentity = sample.call(proxy, proxy) === proxy && fetch(proxy, proxy) === proxy;
            const revokedIdentity = sample(revoked.proxy) === revoked.proxy;
            const accessorIdentity = sample(accessor) === accessor;
            let throwIdentity;
            try { sample(null, "throw"); } catch (error) { throwIdentity = error === thrown; }
            // Observable reads by the program itself exercise all five traps.
            const use = [proxy.value, "value" in proxy, Object.keys(proxy)[0],
                Object.getOwnPropertyDescriptor(proxy, "value").value, proxy instanceof Object, accessor.value];
            const handled = await one.catch(error => error === reason);
            const handledThen = await two.then(null, error => error === reason);
            return { counts, getterReads, setterWrites, stackReads, use, proxyIdentity, revokedIdentity,
                accessorIdentity, throwIdentity, handled, handledThen, value: await value,
                awaitValue: await awaitOnly, sequence, speciesReads, unhandledIdentity,
                oneIdentity, twoIdentity, resolvedIdentity, awaitIdentity, lateIdentity,
                samePromisePrototype: Promise.prototype === originalPromisePrototype,
                sameThen: Promise.prototype.then === originalThen,
                samePromiseMethods: Promise.prototype.catch === originalCatch && Promise.prototype.finally === originalFinally,
                sameObjectPrototype: Object.prototype === originalObjectPrototype,
                proxyConstructor: Proxy === originalProxy, revocable: Proxy.revocable === originalRevocable,
                proxySource: Function.prototype.toString.call(Proxy) };
        })();
    `;
    // node:test treats deliberately unhandled rejections as failures even with
    // a listener. Use a separate V8 process to compare real host notifications.
    const child = spawnSync(process.execPath, ["-e", String.raw`
        const { runInNewContext } = require("node:vm");
        const { readFileSync } = require("node:fs");
        const { preload, wrappers, program } = JSON.parse(readFileSync(0, "utf8"));
        const installProbe = ${installProbe.toString()};
        async function run(observed) {
            const { page } = installProbe({ performance, queueMicrotask }, "top_frame", observed, [
                "const originalProxy = Proxy; const originalRevocable = Proxy.revocable;",
                "const originalPromisePrototype = Promise.prototype; const originalThen = Promise.prototype.then;",
                "const originalCatch = Promise.prototype.catch; const originalFinally = Promise.prototype.finally;",
                "const originalObjectPrototype = Object.prototype;",
            ].join(" "));
            runInNewContext(observed
                ? ["const __qaVersion = 42;", wrappers, "const registerHook = __qaInvoke;"].join(String.fromCharCode(10))
                : "const registerHook = (_, install) => install();", page);
            const rejections = [];
            const collect = (reason, promise) => rejections.push([reason.label, page.expectedRejections.indexOf(promise)]);
            const handled = [];
            const collectHandled = promise => handled.push(page.expectedRejections.indexOf(promise));
            process.on("unhandledRejection", collect);
            process.on("rejectionHandled", collectHandled);
            try {
                runInNewContext(program, page);
                const behavior = await page.behavior;
                await new Promise(resolve => setImmediate(resolve));
                behavior.lateHandled = await page.handleLate();
                await new Promise(resolve => setImmediate(resolve));
                return { behavior, rejections, handled, events: page.__zeusQaScriptletTrace?.events,
                    overhead: page.__zeusQaScriptletTrace?.overhead };
            } finally {
                process.off("unhandledRejection", collect);
                process.off("rejectionHandled", collectHandled);
            }
        }
        (async () => process.stdout.write(JSON.stringify([await run(false), await run(true)])))()
            .catch(error => { console.error(error); process.exitCode = 1; });
    `], { input: JSON.stringify({ preload, wrappers, program }), encoding: "utf8", timeout: 10_000 });
    assert.equal(child.status, 0, child.stderr || String(child.error));
    const [off, on] = JSON.parse(child.stdout);
    assert.deepEqual(on.behavior, off.behavior);
    assert.deepEqual(on.rejections, off.rejections);
    assert.deepEqual(on.rejections.sort((a, b) => a[1] - b[1]),
        [["rejected", 0], ["rejected", 1], ["callback", 2], ["rejected", 3]]);
    assert.deepEqual(on.handled, off.handled);
    assert.deepEqual(on.handled, [3]);
    assert.deepEqual(on.behavior.counts, { get: 1, has: 1, ownKeys: 1, getOwnPropertyDescriptor: 2, getPrototypeOf: 1 });
    assert.equal(on.behavior.getterReads, 1);
    assert.equal(on.behavior.setterWrites, 0);
    assert.equal(on.behavior.stackReads, 0);
    assert.equal(on.behavior.value, 23);
    assert.equal(on.behavior.awaitValue, 23);
    for (const name of ["proxyIdentity", "revokedIdentity", "accessorIdentity", "throwIdentity",
        "handled", "handledThen", "unhandledIdentity", "oneIdentity", "twoIdentity",
        "resolvedIdentity", "awaitIdentity", "lateIdentity", "lateHandled", "samePromisePrototype",
        "sameThen", "samePromiseMethods", "sameObjectPrototype", "proxyConstructor", "revocable"]) {
        assert.equal(on.behavior[name], true, name);
    }
    const handlers = on.events.filter(row => row.phase === "handler_executed");
    assert.deepEqual(handlers.map(row => [row.scriptlet, row.status, row.observation_scope, row.observability_reason]), [
        ["direct_async", "unknown", "unobservable", "async_promise_unobserved_non_interfering"],
    ]);
    assert.ok(handlers[0].finished_epoch_ms >= handlers[0].started_epoch_ms);

    const { overhead } = on;
    for (const kind of ["wrapper", "record"]) {
        assert.ok(overhead[kind + "_calls"] > 0, kind);
        assert.ok(Number.isFinite(overhead[kind + "_ms"]) && overhead[kind + "_ms"] >= 0, kind);
    }
    assert.equal(overhead.snapshot_calls, 0);
    assert.equal(overhead.diff_calls, 0);
    assert.ok(overhead.total_ms > 0);
    assert.equal(overhead.total_ms, overhead.record_ms + overhead.diff_ms + overhead.wrapper_ms + overhead.snapshot_ms);
    assert.ok(overhead.max_call_ms <= overhead.total_ms);
});

test("observer ON and OFF preserve installed function and descriptor identity", () => {
    const source = readFileSync(join(__dirname, "../../host/scriptlet_source.rs"), "utf8");
    const wrappers = source.split('let trace_fn = r#"')[1].split('"#;')[0];
    const run = observed => {
        const { page } = installProbe({}, "subframe", observed, `
            const originalObjectPrototype = Object.prototype;
            window.XMLHttpRequest = class { open(method, url) { this.opened = [method, url]; } };
            const originalOpen = XMLHttpRequest.prototype.open;
        `);
        const behavior = runInNewContext((observed
            ? "const __qaVersion = 7;\n" + wrappers + "const registerHook = __qaInvoke;\n"
            : "const registerHook = (_, install) => install();\n") + String.raw`
            const marker = Symbol("marker");
            const thrown = {};
            const result = {};
            const receiver = {};
            const setter = function sampleSetter(value) { this.setterValue = value; };
            const getter = function sampleGetter() { return this.setterValue; };
            function installed(first, second) {
                if (first === thrown) throw first;
                if (new.target) { this.data = [first, second, new.target]; return; }
                return this === receiver && first === result && arguments.length === 2 ? first : second;
            }
            function send(value) { return this.opened[0] === "PATCH" ? value : undefined; }
            Object.defineProperty(installed, marker, { value: result });
            const installerResult = registerHook("install", () => {
                window.fetch = installed;
                XMLHttpRequest.prototype.send = send;
                Object.defineProperty(window, "sample", { configurable: true, get: getter, set: setter });
                Object.defineProperty(window, "DOMParser", { value: installed, writable: true });
                Object.defineProperty(window, "Worker", { value: installed });
                Object.defineProperty(window, "Audio", { get: getter, set: setter });
                return 42;
            }, "sample");
            const fn = window.fetch;
            const base = new fn("first", "second");
            class Derived extends fn {}
            const sub = new Derived("third", "fourth");
            const descriptor = Object.getOwnPropertyDescriptor(window, "sample");
            const lockedMethod = Object.getOwnPropertyDescriptor(window, "DOMParser");
            const readonlyMethod = Object.getOwnPropertyDescriptor(window, "Worker");
            const lockedAccessor = Object.getOwnPropertyDescriptor(window, "Audio");
            let callThrow, invokeThrow;
            try { fn(thrown); } catch (error) { callThrow = error === thrown; }
            try { registerHook("throws", () => { throw thrown; }); } catch (error) { invokeThrow = error === thrown; }
            window.sample = result;
            const xhr = new XMLHttpRequest();
            xhr.open("PATCH", "https://example.test/api");
            ({
                installerResult, name: fn.name, length: fn.length,
                sameFunction: fn === installed,
                sameKeys: Reflect.ownKeys(fn).every((key, i) => key === Reflect.ownKeys(installed)[i]),
                ownProperty: Object.getOwnPropertyDescriptor(fn, marker).value === result,
                samePrototype: Object.getPrototypeOf(fn) === Object.getPrototypeOf(installed),
                sameObjectPrototype: Object.prototype === originalObjectPrototype,
                exactCall: fn.call(receiver, result, null) === result,
                exactConstruct: base.data[0] === "first" && base.data[1] === "second" && base.data[2] === installed,
                exactSubclass: sub.data[2] === Derived && sub instanceof Derived && sub instanceof installed,
                callThrow, invokeThrow,
                accessor: descriptor.get === getter && descriptor.set === setter && window.sample === result,
                xhr: xhr.open === originalOpen && xhr.send === send && xhr.send(result) === result,
                nonConfigurableWritable: lockedMethod.value === installed && !lockedMethod.configurable && lockedMethod.writable,
                readOnly: readonlyMethod.value === installed && !readonlyMethod.configurable && !readonlyMethod.writable,
                nonConfigurableAccessor: lockedAccessor.get === getter && lockedAccessor.set === setter && !lockedAccessor.configurable,
            });
        `, page);
        return { behavior: { ...behavior }, events: Array.from(page.__zeusQaScriptletTrace?.events ?? []) };
    };
    const off = run(false);
    const on = run(true);
    assert.deepEqual(on.behavior, off.behavior);
    const { installerResult, name, length, ...checks } = on.behavior;
    assert.deepEqual([installerResult, name, length], [42, "installed", 2]);
    for (const [check, passed] of Object.entries(checks)) assert.equal(passed, true, check);
    const hooks = on.events.filter(row => row.phase === "hook_installed");
    assert.deepEqual(Object.fromEntries(hooks.map(row => [row.target, row.observability_reason])), {
        fetch: "hook_identity_preserved", "window.sample": "hook_identity_preserved",
        "XMLHttpRequest.prototype.send": "hook_identity_preserved",
        DOMParser: "non_configurable_hook", Worker: "non_configurable_hook", Audio: "non_configurable_hook",
    });
    assert.ok(on.events.every(row => row.phase !== "handler_executed"));
});

test("SPA playing requires a session loaded after the transition", () => {
    const { page, at, media } = installProbe();
    const video = new page.HTMLMediaElement();
    const nav = page.__zeusQaNavTransitions;
    const pipeline = page.__zeusQaMediaPipeline;
    media("loadstart", video);
    media("playing", video);
    const previous = pipeline.events.at(-1).playback_session_id;
    at(10);
    page.history.pushState({}, "", "/next");

    at(11);
    media("playing", video);
    assert.equal(nav.events[0].pre_transition_session_id, previous);
    assert.equal(nav.events[0].awaiting_new_session, true);
    assert.equal(nav.events[0].first_playing_since_transition_ms, null);
    assert.equal(pipeline.events.at(-1).stale_pre_transition_session, true);
    assert.equal(pipeline.events.at(-1).first_playing_since_transition_ms, null);

    at(12);
    media("loadstart", video);
    at(16);
    media("playing", video);
    assert.equal(nav.events[0].awaiting_new_session, false);
    assert.equal(nav.events[0].first_playing_since_transition_ms, 6);
    assert.equal(pipeline.events.at(-1).first_playing_since_transition_ms, 6);
    assert.equal(nav.events[0].first_playing_session_id, pipeline.events.at(-1).playback_session_id);
    assert.notEqual(nav.events[0].first_playing_session_id, previous);

    at(20);
    page.history.pushState({}, "", "/new-element");
    at(21);
    const replacement = new page.HTMLMediaElement();
    media("loadstart", replacement);
    at(23);
    media("playing", replacement);
    assert.equal(nav.events[1].first_playing_since_transition_ms, 3);
    assert.notEqual(nav.events[1].first_playing_session_id, nav.events[0].first_playing_session_id);
});

function installMediaProbe(observed = true, location = new URL("https://example.test/start"), overrides = {}) {
    const addError = new DOMException("cannot add buffer", "NotSupportedError");
    const appendError = new DOMException("cannot append buffer", "QuotaExceededError");
    const loadError = new DOMException("load failed: ?token=secret", "InvalidStateError");
    const removeError = new DOMException("buffer not found: ?token=secret", "NotFoundError");
    class SourceBuffer extends EventTarget {
        appendBuffer(data) { if (!data) throw appendError; }
        abort() {}
    }
    class MediaSource extends EventTarget {
        #buffers = new Set();
        get readyState() { return this.#buffers ? "open" : "closed"; }
        addSourceBuffer(type) {
            if (!type) throw addError;
            const buffer = new SourceBuffer();
            this.#buffers.add(buffer);
            return buffer;
        }
        removeSourceBuffer(buffer) {
            if (!this.#buffers.delete(buffer)) throw removeError;
            return buffer;
        }
        endOfStream() {}
    }
    class Element {
        getAttribute(name) { return this[name.toLowerCase() + "Value"] ?? null; }
        setAttribute(name, value) { this[String(name).toLowerCase() + "Value"] = String(value); return this; }
        removeAttribute(name) { delete this[String(name).toLowerCase() + "Value"]; return this; }
    }
    class HTMLMediaElement extends Element {
        #object = null;
        #ready = 0;
        #network = 0;
        #paused = true;
        #time = 0;
        localName = "video";
        buffered = { length: 0 };
        get srcObject() { return this.#object; }
        set srcObject(value) { this.#object = value; }
        get src() {
            if (!(#paused in this)) throw new TypeError("invalid media receiver");
            return this.srcValue ?? "";
        }
        set src(value) { this.srcValue = String(value); }
        get currentSrc() { return this.current ?? ""; }
        get readyState() { return this.#ready; }
        get networkState() { return this.#network; }
        get paused() { return this.#paused; }
        get currentTime() { return this.#time; }
        play() {
            this.#paused = false;
            this.#time = 1.25;
            this.#ready = 4;
            this.#network = 2;
            this.onMediaEvent?.("playing");
            return "play-result";
        }
        load() {
            if (this.failLoad) throw loadError;
            this.#paused = true;
            this.#time = 0;
            this.#ready = 0;
            this.#network = 1;
            this.onMediaEvent?.("loadstart");
            return "load-result";
        }
    }
    let nextUrl = 0;
    class PageUrl extends URL {
        static createObjectURL() { return "blob:https://example.test/" + ++nextUrl; }
        static revokeObjectURL(url) { return String(url).startsWith("blob:"); }
    }
    return {
        ...installProbe({ MediaSource, SourceBuffer, HTMLMediaElement, Element, DOMException,
            URL: PageUrl, location, ...overrides }, "top_frame", observed),
        addError, appendError, loadError, removeError,
    };
}

test("nested forwarding retains caller order and provenance without changing calls", () => {
    const run = (observed, getter) => {
        const { page, loadError, fire } = installMediaProbe(observed, new URL("https://app.example.test/"));
        const runScript = (source, filename) => runInNewContext(source, page, { filename });
        page.expectedLoadError = loadError;
        runScript(`
            Error.stackTraceLimit = 32;
            const video = new HTMLMediaElement();
            const expectedApiError = {};
            function scheduledCallback(value) {
                __qaInvoke(false);
                return value;
            }
            function __qaInvoke(fail) {
                try {
                    if (fail) throw expectedApiError;
                    return JSON.parse('{"value":42}').value;
                } finally {
                    window.__zeusQaScriptletTrace?.record({ phase: "mutation", status: "applied" });
                }
            }
            const trampoline = new Proxy(function __qaWrapFixture(op, fail) {
                if (op === "api") return __qaInvoke(fail);
                if (op === "timer") return setTimeout(scheduledCallback, 250, 7);
                video.failLoad = fail;
                return video.load();
            }, {
                apply(fn, receiver, args) { return Reflect.apply(fn, receiver, args); }
            });
        `, "https://app.example.test/fixture.js");
        runScript(`
            function thirdPartyHelper(op, fail) { return trampoline(op, fail); }
        `, "https://fixture-user:fixture-password@cdn.other.test/lib.js#frag");
        runScript(`
            function pageBusinessLogic(op, fail) { return thirdPartyHelper(op, fail); }
        `, "https://app.example.test/app.js?token=secret");
        runScript(`
            const injectedEntry = eval("(function injectedEntry(op, fail) { return pageBusinessLogic(op, fail); })\\n//# sourceURL=VM724");
        `, "https://app.example.test/setup.js");
        runScript(`
            function extensionEntry(op, fail) { return injectedEntry(op, fail); }
        `, "chrome-extension://example-extension/bridge.js?private=value#private-fragment");
        runScript(`
            function firstHop(op, fail) { return extensionEntry(op, fail); }
            function secondHop(op, fail) { return firstHop(op, fail); }
            function thirdHop(op, fail) { return secondHop(op, fail); }
        `, "https://app.example.test/driver.js");
        if (getter) runScript(`
            Object.defineProperty(${getter[0]}, "${getter[1]}", {
                configurable: true, get() { window.getterReads++; return undefined; }
            });
        `, "getter-fixture.js");
        page.getterReads = 0;
        const results = runScript(`
            const results = [thirdHop("api", false), thirdHop("load", false)];
            try { thirdHop("api", true); } catch (error) { results.push(error === expectedApiError); }
            try { thirdHop("load", true); } catch (error) { results.push(error === expectedLoadError); }
            const timerId = thirdHop("timer");
            [...results, timerId];
        `, "https://app.example.test/test.js");
        const outcome = [...results, fire(results.at(-1)), page.getterReads];
        return {
            outcome,
            rows: observed ? [
                page.__zeusQaScriptletTrace.events[0],
                page.__zeusQaMediaPipeline.events.find(row => row.op === "load_reinit"),
                page.__zeusQaRuntimeDiag.long_timers[0],
            ] : [],
            callbackTrace: page.__zeusQaScriptletTrace?.events.at(-1),
        };
    };
    const off = run(false);
    const on = run(true);
    assert.deepEqual(on.outcome, off.outcome);
    assert.deepEqual(on.outcome, [42, "load-result", true, true, 1, 7, 0]);
    assert.equal(on.callbackTrace.primary_caller.fn_name, "scheduledCallback");
    assert.ok(on.callbackTrace.caller_stack.every(frame => !/(?:__trace|\bwrapped\b)/.test(frame.fn_name)));
    for (const row of on.rows) {
        const stack = JSON.parse(JSON.stringify(row.caller_stack));
        assert.deepEqual(stack.map(({ fn_name, role, script_origin_kind, origin, path }) =>
            [fn_name, role, script_origin_kind, origin, path]), [
            ["Object.apply", "wrapper", "same_origin_page", "https://app.example.test", "/fixture.js"],
            ["thirdPartyHelper", "subject", "third_party_script", "https://cdn.other.test", "/lib.js"],
            ["pageBusinessLogic", "subject", "same_origin_page", "https://app.example.test", "/app.js"],
            ["injectedEntry", "subject", "injected_or_eval", null, null],
            ["extensionEntry", "subject", "extension_or_internal", "chrome-extension://example-extension", "/bridge.js"],
            ...["firstHop", "secondHop", "thirdHop"].map(name =>
                [name, "subject", "same_origin_page", "https://app.example.test", "/driver.js"]),
        ]);
        assert.ok(stack.every(frame => !/(?:__qa|__trace|\brecord\b)/.test(frame.fn_name)));
        assert.doesNotMatch(JSON.stringify(stack), /[?#@]|fixture-user|fixture-password|private-fragment|secret/);
        const { role, ...subject } = stack[1];
        assert.deepEqual(JSON.parse(JSON.stringify(row.primary_caller)), subject);
        assert.equal(row.caller, `thirdPartyHelper:${subject.line}:${subject.col}`);
    }
    for (const getter of [["Error", "prepareStackTrace"], ["Error", "stackTraceLimit"], ["Error.prototype", "stack"]]) {
        const guarded = run(true, getter);
        assert.deepEqual(guarded.outcome, run(false, getter).outcome, getter.join("."));
        assert.equal(guarded.outcome.at(-1), 0);
        for (const row of guarded.rows) {
            assert.equal(row.caller_stack, null);
            assert.equal(row.primary_caller, null);
            assert.ok(row.caller === null || row.caller === "unknown");
        }
    }
});

test("appendBuffer totals follow the bound element across load sessions", () => {
    const { page, at, media } = installMediaProbe();
    const source = new page.MediaSource();
    const buffer = source.addSourceBuffer("video/mp4");
    const video = new page.HTMLMediaElement();
    video.srcObject = source;
    const pipeline = page.__zeusQaMediaPipeline;
    media("loadstart", video);
    buffer.appendBuffer(new Uint8Array(5));
    at(10);
    media("loadstart", video);
    buffer.appendBuffer(new Uint8Array(7));
    at(20);
    buffer.appendBuffer(new Uint8Array(11));
    const summary = pipeline.append_summary;
    assert.equal(summary.total_bytes, 23);
    assert.equal(summary.by_session.length, 2);
    assert.equal(summary.by_session[0].total_bytes, 5);
    assert.equal(summary.by_session[1].total_bytes, 18);
    assert.equal(summary.by_session[1].first_append_epoch_ms, 1010);
    assert.equal(summary.by_session[1].last_append_epoch_ms, 1020);
    assert.equal(summary.by_session[1].by_mime["video/mp4"].count, 2);
    assert.equal(pipeline.buffer_appends[2].session_id, summary.by_session[1].session_id);
    assert.equal(pipeline.buffer_appends[2].media_instance_id, pipeline.events.at(-1).media_instance_id);
});

test("concurrent videos keep MSE sources, buffers, sessions and totals separate", () => {
    const { page, media } = installMediaProbe();
    const [v1, v2] = [new page.HTMLMediaElement(), new page.HTMLMediaElement()];
    const [ms1, ms2, unbound] = Array.from({ length: 3 }, () => new page.MediaSource());
    const [sb1, sb2, orphan] = [ms1, ms2, unbound].map(ms => ms.addSourceBuffer("video/mp4"));
    const url = page.URL.createObjectURL(ms2);
    v1.srcObject = ms1;
    v2.setAttribute("SRC", url);
    media("loadstart", v1);
    media("loadstart", v2);
    page.URL.revokeObjectURL(url);
    media("loadedmetadata", v2); // Revocation leaves an already observed binding intact.
    const pipeline = page.__zeusQaMediaPipeline;
    const owners = pipeline.events.filter(row => row.ev === "loadstart");
    const sourceIds = pipeline.events.filter(row => row.op === "addSourceBuffer").map(row => row.media_source_id);
    assert.equal(new Set(sourceIds).size, 3);
    const v1Owner = [sourceIds[0], owners[0].media_instance_id, owners[0].playback_session_id, "confirmed"];
    const v2Owner = [sourceIds[1], owners[1].media_instance_id, owners[1].playback_session_id, "confirmed"];
    const noOwner = [sourceIds[2], null, null, "unknown"];
    const owner = row => [row.media_source_id, row.media_instance_id, row.session_id, row.ownership_status];
    sb1.appendBuffer(new Uint8Array(2));
    sb2.appendBuffer(new Uint8Array(7));
    orphan.appendBuffer(new Uint8Array(13));
    sb1.appendBuffer(new Uint8Array(3));
    sb2.appendBuffer(new Uint8Array(11));
    sb1.abort();
    ms2.endOfStream();
    const appends = Array.from(pipeline.buffer_appends);
    assert.deepEqual(appends.map(owner), [v1Owner, v2Owner, noOwner, v1Owner, v2Owner]);
    const summary = Array.from(pipeline.append_summary.by_session);
    assert.deepEqual(summary.map(row => [...owner(row), row.total_count, row.total_bytes]),
        [[...v1Owner, 2, 5], [...v2Owner, 2, 18]]);
    assert.equal(pipeline.append_summary.total_bytes, 36);
    assert.deepEqual(Array.from(pipeline.events.slice(-2), owner), [v1Owner, v2Owner]);

    v2.src = "https://example.test/replacement";
    sb2.appendBuffer(new Uint8Array(1));
    assert.deepEqual(owner(pipeline.buffer_appends.at(-1)), [sourceIds[1], null, null, "unknown"]);
    const replacement = new page.HTMLMediaElement();
    replacement.src = url;
    media("loadstart", replacement);
    sb2.appendBuffer(new Uint8Array(1));
    assert.deepEqual(owner(pipeline.buffer_appends.at(-1)), [sourceIds[1], null, null, "unknown"]);

    const fromSourceElement = page.URL.createObjectURL(ms2);
    media("loadstart", replacement);
    replacement.current = fromSourceElement;
    // The current resource may come from a child <source> element.
    replacement.removeAttribute("src");
    media("loadstart", replacement);
    media("loadedmetadata", replacement);
    sb2.appendBuffer(new Uint8Array(1));
    const metadata = pipeline.events.at(-1);
    assert.deepEqual(owner(pipeline.buffer_appends.at(-1)), [sourceIds[1],
        metadata.media_instance_id, metadata.playback_session_id, "confirmed"]);
});

test("MSE exceptions preserve the thrown object and leave ownership usable", () => {
    for (const observed of [false, true]) {
        const { page, media, addError, appendError } = installMediaProbe(observed);
        const source = new page.MediaSource();
        const video = new page.HTMLMediaElement();
        video.src = page.URL.createObjectURL(source);
        media("loadstart", video);
        assert.throws(() => source.addSourceBuffer(""), error => error === addError);
        const buffer = source.addSourceBuffer("video/mp4");
        assert.throws(() => buffer.appendBuffer(null), error => error === appendError);
        const data = new Uint8Array(5);
        let getterReads = 0;
        Object.defineProperty(data, "byteLength", { get() { getterReads++; } });
        buffer.appendBuffer(data);
        assert.equal(getterReads, 0);
        if (!observed) continue;
        const pipeline = page.__zeusQaMediaPipeline;
        const [addFailure, added] = pipeline.events.slice(-2);
        const [appendFailure, appended] = pipeline.buffer_appends;
        assert.equal(addFailure.outcome_status, "threw");
        assert.equal(addFailure.reason, "NotSupportedError");
        assert.equal(appendFailure.outcome_status, "threw");
        assert.equal(appendFailure.reason, "QuotaExceededError");
        for (const row of [addFailure, added, appendFailure, appended]) {
            assert.equal(row.media_source_id, added.media_source_id);
            const load = pipeline.events.find(row => row.ev === "loadstart");
            assert.equal(row.session_id, load.playback_session_id);
            assert.equal(row.media_instance_id, load.media_instance_id);
            assert.equal(row.ownership_status, "confirmed");
        }
        assert.equal(pipeline.append_summary.total_count, 1);
        assert.equal(appended.byte_length, 5);
    }
});

function mediaLifecycleScenario(observed, patchBuiltins = false) {
    const { page, at, media, appendError, loadError, removeError } = installMediaProbe(observed);
    const builtinCalls = patchBuiltins ? countPageBuiltins(page) : null;
    const video = new page.HTMLMediaElement();
    const source1 = new page.MediaSource();
    const source2 = new page.MediaSource();
    const url = page.URL.createObjectURL(source1);
    const buffer = source1.addSourceBuffer("video/mp4");
    const external = "https://alice:password@example.test/video.mp4?token=secret";
    const events = [];
    const states = [];
    const results = [];
    const thrown = [];
    let coercions = 0;
    let getterReads = 0;
    const readTime = Object.getOwnPropertyDescriptor(page.HTMLMediaElement.prototype, "currentTime").get;
    Object.defineProperty(video, "currentTime", { get() { getterReads++; return readTime.call(this); } });
    video.onMediaEvent = event => {
        events.push(event);
        media(event, video);
    };
    const capture = () => ({ src:video.src, srcObject:video.srcObject === source1 ? "source1" :
        video.srcObject === source2 ? "source2" : video.srcObject,
        readyState:video.readyState, networkState:video.networkState, paused:video.paused,
        currentTime:readTime.call(video), attribute:video.getAttribute("src") });
    const step = (time, invoke, expectedError) => {
        at(time);
        if (expectedError) {
            assert.throws(invoke, error => {
                thrown.push([error.name, error.message]);
                return error === expectedError;
            });
        } else {
            const result = invoke();
            results.push(result === video ? "same-media" : result === buffer ? "same-buffer" : result);
        }
        states.push(capture());
    };
    const srcSetter = Object.getOwnPropertyDescriptor(page.HTMLMediaElement.prototype, "src").set;
    const srcObjectSetter = Object.getOwnPropertyDescriptor(page.HTMLMediaElement.prototype, "srcObject").set;
    step(10, () => srcObjectSetter.call(video, source1));
    step(15, () => video.play());
    step(20, () => srcObjectSetter.call(video, source2));
    const runLoad = video.onMediaEvent;
    video.onMediaEvent = event => { at(33); runLoad(event); };
    step(30, () => video.load());
    video.onMediaEvent = runLoad;
    step(40, () => srcObjectSetter.call(video, null));
    step(50, () => srcSetter.call(video, url));
    step(55, () => video.setAttribute("SRC", { toString() { coercions++; return url; } }));
    if (patchBuiltins) {
        step(56, () => buffer.appendBuffer(new Uint8Array([1, 2, 3])));
        step(57, () => buffer.appendBuffer(null), appendError);
    }
    step(60, () => source1.removeSourceBuffer(buffer));
    step(61, () => source1.removeSourceBuffer(buffer), removeError);
    step(70, () => page.URL.revokeObjectURL(url));
    step(80, () => video.removeAttribute("src"));
    step(90, () => srcSetter.call(video, external));
    video.failLoad = true;
    step(100, () => video.load(), loadError);
    const customError = new Proxy({}, { get() { throw new Error("page getter invoked"); } });
    at(110);
    assert.throws(() => srcSetter.call(video, { toString() { coercions++; throw customError; } }),
        error => error === customError);
    // Both event readout and operation wrappers must use the captured getter.
    step(120, () => video.removeAttribute({ toString() { coercions++; return "title"; } }));
    assert.equal(getterReads, 0);
    return { pipeline:page.__zeusQaMediaPipeline, behavior:{ events, results, thrown, states, coercions }, builtinCalls };
}

test("media lifecycle records operation timestamps, transitions, and causal evidence", () => {
    const { pipeline } = mediaLifecycleScenario(true);
    const rows = JSON.parse(JSON.stringify(pipeline.events.filter(row => row.kind === "media_lifecycle")))
        .sort((a, b) => a.epoch_ms - b.epoch_ms);
    assert.deepEqual(rows.map(row => [row.t_ms, row.epoch_ms, row.op, row.status]), [
        [10, 1010, "attach_src_object", "ok"],
        [20, 1020, "reinit_src_object", "ok"],
        [30, 1030, "load_reinit", "ok"],
        [40, 1040, "detach_src_object", "ok"],
        [50, 1050, "attach_src", "ok"],
        [55, 1055, "reinit_src", "ok"],
        [60, 1060, "remove_source_buffer", "ok"],
        [61, 1061, "remove_source_buffer", "failed"],
        [70, 1070, "revoke_object_url", "ok"],
        [80, 1080, "detach_src", "ok"],
        [90, 1090, "attach_src", "ok"],
        [100, 1100, "load_reinit", "failed"],
        [110, 1110, "reinit_src", "failed"],
    ]);
    assert.ok(rows.every(row => row.media_instance_id === "m1"));
    const [attach, replace, load, detachObject, blob, attr, remove, failedRemove, revoke,
        detach, untracked, failedLoad, failedConversion] = rows;
    assert.deepEqual(attach.before_state, { has_src:false, src_kind:"none", has_src_object:false,
        media_source_id:null, ready_state:0, network_state:0, paused:true, current_time_ms:0,
        playback_session_id:null });
    assert.deepEqual(attach.state_diff, { has_src_object:true, media_source_id:"ms_1" });
    assert.deepEqual(attach.after_state, { ...attach.before_state, ...attach.state_diff });
    assert.deepEqual([replace.previous_media_source_id, replace.media_source_id], ["ms_1", "ms_2"]);
    assert.equal(replace.before_state.current_time_ms, 1250);
    assert.deepEqual(load.state_diff, { ready_state:0, network_state:1, paused:true,
        current_time_ms:0, playback_session_id:"s1" });
    assert.deepEqual([load.previous_session_id, load.playback_session_id], [null, "s1"]);
    assert.equal(detachObject.previous_session_id, "s1");
    assert.deepEqual(detachObject.state_diff, { has_src_object:false, media_source_id:null });
    assert.deepEqual(blob.state_diff, { has_src:true, src_kind:"blob", media_source_id:"ms_1" });
    assert.deepEqual(attr.state_diff, {});
    assert.deepEqual([remove.media_source_id, remove.source_buffer_id, remove.causal_basis],
        ["ms_1", "sb_1", "buffer_membership"]);
    assert.deepEqual([failedRemove.source_buffer_id, failedRemove.causal_basis, failedRemove.error_name],
        ["sb_1", "direct_api_call", "NotFoundError"]);
    assert.deepEqual([revoke.media_source_id, revoke.causal_basis], ["ms_1", "object_url_binding"]);
    assert.deepEqual(detach.state_diff, { has_src:false, src_kind:"none", media_source_id:null });
    assert.deepEqual([detach.causal_certainty, detach.causal_basis], ["inferred", "retained_object_url_binding"]);
    assert.deepEqual([untracked.media_source_id, untracked.causal_certainty, untracked.causal_basis],
        [null, "unknown", "untracked_src_url"]);
    assert.equal(untracked.after_state.src_kind, "http");
    assert.ok(rows.slice(0, 9).every(row => row.causal_certainty === "confirmed"));
    assert.equal(failedLoad.error_name, "InvalidStateError");
    assert.equal(failedConversion.error_name, "UnknownError");
    for (const row of [failedLoad, failedRemove, failedConversion]) {
        assert.deepEqual(row.before_state, row.after_state);
        assert.deepEqual(row.state_diff, {});
    }
    assert.ok(rows.every(row => ["unknown", "page_or_scriptlet", "observer_filtered_out"].includes(row.caller_source)));
    assert.doesNotMatch(JSON.stringify(rows), /alice|password|token|secret|example\.test/);
});

test("media lifecycle observation ON and OFF preserve playback, return values and exact exceptions", () => {
    const off = mediaLifecycleScenario(false);
    const on = mediaLifecycleScenario(true);
    assert.equal(off.pipeline, undefined);
    assert.deepEqual(on.behavior, off.behavior);
    assert.deepEqual(on.behavior.events, ["playing", "loadstart"]);
    assert.equal(on.behavior.coercions, 3);
    assert.deepEqual(on.behavior.states.at(-1), {
        src:"https://alice:password@example.test/video.mp4?token=secret", srcObject:null,
        readyState:0, networkState:1, paused:true, currentTime:0,
        attribute:"https://alice:password@example.test/video.mp4?token=secret",
    });
});

test("stream diagnostics observe the caller's reads without pulling extra chunks", async () => {
    const { ReadableStream, ReadableStreamDefaultReader } = require("node:stream/web");
    class TestResponse extends Response {
        get url() { return "https://example.test/media?token=secret#fragment"; }
        get body() { return super.body; }
    }
    const { page, at } = installProbe({ Response: TestResponse, ReadableStream, ReadableStreamDefaultReader });
    const stream = new ReadableStream({
        start(controller) {
            controller.enqueue(Uint8Array.of(1, 2));
            controller.enqueue(Uint8Array.of(3));
            controller.close();
        }
    });
    const response = new TestResponse(stream);
    assert.equal(response.body, stream);
    const reader = response.body.getReader();
    assert.equal(stream.locked, true);
    at(10);
    assert.deepEqual((await reader.read()).value, Uint8Array.of(1, 2));
    at(20);
    assert.deepEqual((await reader.read()).value, Uint8Array.of(3));
    assert.equal((await reader.read()).done, true);
    reader.releaseLock();
    assert.equal(stream.locked, false);
    const rows = page.__zeusQaRuntimeDiag.data_consumptions;
    assert.equal(rows.length, 1);
    assert.equal(rows[0].kind, "stream_read");
    assert.equal(rows[0].url, "https://example.test/media");
    assert.equal(rows[0].read_count, 3);
    assert.equal(rows[0].chunk_count, undefined);
    assert.equal(rows[0].byte_length, undefined);
    assert.equal(rows[0].outcome_status, "unobserved");
    assert.equal(rows[0].first_epoch_ms, 1010);
    assert.equal(rows[0].last_epoch_ms, 1020);
});

test("media Promise observation preserves handled and unhandled rejections", () => {
    const child = spawnSync(process.execPath, ["-e", `
        const assert = require("node:assert/strict");
        const { runInNewContext } = require("node:vm");
        const { readFileSync } = require("node:fs");
        const preload = readFileSync(0, "utf8");
        const installProbe = ${installProbe.toString()};
        async function run(observed) {
            const nativePromises = [];
            const reasons = new Map();
            const result = new Uint8Array([8]);
            const operation = (kind, mode) => {
                if (mode === "resolve") {
                    const promise = Promise.resolve(result);
                    nativePromises.push(promise);
                    return promise;
                }
                const reason = new Error(kind + ":" + mode);
                reasons.set(reason.message, reason);
                if (mode === "throw") throw reason;
                const promise = Promise.reject(reason);
                nativePromises.push(promise);
                return promise;
            };
            class ReadableStreamDefaultReader {
                read(mode) { return operation("read", mode); }
            }
            class ReadableStream {
                getReader() { return new ReadableStreamDefaultReader(); }
            }
            class Response {
                stream = new ReadableStream();
                get body() { return this.stream; }
                get url() { return "https://example.test/body"; }
                arrayBuffer(mode) { return operation("arrayBuffer", mode); }
            }
            const { page } = installProbe({ Response, ReadableStream, ReadableStreamDefaultReader, Promise },
                "top_frame", observed, "const originalThen = Promise.prototype.then;");
            assert.equal(runInNewContext("Promise.prototype.then === originalThen", page), true);
            const response = new Response();
            const reader = response.body.getReader();
            const unhandled = [];
            const lateHandled = [];
            const onUnhandled = (reason, promise) => unhandled.push([
                reason.message, reason === reasons.get(reason.message), nativePromises.indexOf(promise)
            ]);
            const onHandled = promise => lateHandled.push(nativePromises.indexOf(promise));
            process.on("unhandledRejection", onUnhandled);
            process.on("rejectionHandled", onHandled);
            try {
                const late = [];
                for (const [receiver, kind] of [[response, "arrayBuffer"], [reader, "read"]]) {
                    for (const mode of ["unhandled", "handled", "late", "resolve"]) {
                        const promise = receiver[kind](mode);
                        assert.equal(promise, nativePromises.at(-1));
                        if (mode === "handled") await assert.rejects(promise, e => e === reasons.get(kind + ":handled"));
                        if (mode === "late") late.push([promise, kind]);
                        if (mode === "resolve") assert.equal(await promise, result);
                    }
                    assert.throws(() => receiver[kind]("throw"), e => e === reasons.get(kind + ":throw"));
                }
                await new Promise(resolve => setImmediate(resolve));
                for (const [promise, kind] of late) await assert.rejects(promise, e => e === reasons.get(kind + ":late"));
                await new Promise(resolve => setImmediate(resolve));
                if (observed) {
                    const rows = page.__zeusQaRuntimeDiag.data_consumptions;
                    assert.equal(rows.length, 5);
                    assert.equal(rows.find(row => row.kind === "stream_read").read_count, 4);
                    assert.ok(rows.every(row => row.outcome_status === "unobserved"));
                }
                return { unhandled, lateHandled };
            } finally {
                process.off("unhandledRejection", onUnhandled);
                process.off("rejectionHandled", onHandled);
            }
        }
        async function runNative(observed) {
            const { ReadableStream, ReadableStreamDefaultReader } = require("node:stream/web");
            class NativeResponse extends Response {
                get body() { return super.body; }
                get url() { return "https://example.test/body"; }
            }
            const { page } = installProbe({ Response: NativeResponse, ReadableStream, ReadableStreamDefaultReader, Promise },
                "top_frame", observed, "const originalThen = Promise.prototype.then;");
            assert.equal(runInNewContext("Promise.prototype.then === originalThen", page), true);
            const streamError = new Error("native stream error");
            const response = new NativeResponse("already consumed");
            await response.arrayBuffer();
            const stream = new ReadableStream({ start(controller) { controller.error(streamError); } });
            const reader = new NativeResponse(stream).body.getReader();
            const rejections = [];
            const lateHandled = [];
            const onUnhandled = (reason, promise) => rejections.push({ reason, promise });
            const onHandled = promise => lateHandled.push(promise);
            process.on("unhandledRejection", onUnhandled);
            process.on("rejectionHandled", onHandled);
            try {
                const arrayBuffer = response.arrayBuffer();
                const read = reader.read();
                await assert.rejects(response.arrayBuffer(), TypeError);
                await assert.rejects(reader.read(), e => e === streamError);
                await new Promise(resolve => setImmediate(resolve));
                assert.equal(rejections.length, 2);
                const arrayBufferError = rejections.find(row => row.promise === arrayBuffer)?.reason;
                assert.ok(arrayBufferError instanceof TypeError);
                assert.equal(rejections.find(row => row.promise === read)?.reason, streamError);
                await assert.rejects(arrayBuffer, e => e === arrayBufferError);
                await assert.rejects(read, e => e === streamError);
                await new Promise(resolve => setImmediate(resolve));
                assert.deepEqual(lateHandled, [arrayBuffer, read]);
                return [arrayBufferError.name, arrayBufferError.message, streamError.message];
            } finally {
                process.off("unhandledRejection", onUnhandled);
                process.off("rejectionHandled", onHandled);
            }
        }
        (async () => {
            const off = await run(false);
            const on = await run(true);
            off.native = await runNative(false);
            on.native = await runNative(true);
            process.stdout.write(JSON.stringify([off, on]));
        })()
            .catch(error => { console.error(error); process.exitCode = 1; });
    `], { input: preload, encoding: "utf8", timeout: 10_000 });
    assert.equal(child.status, 0, child.stderr || String(child.error));
    const [off, on] = JSON.parse(child.stdout);
    assert.deepEqual(on, off);
    assert.deepEqual(on.unhandled, [["arrayBuffer:unhandled", true, 0], ["arrayBuffer:late", true, 2],
        ["read:unhandled", true, 4], ["read:late", true, 6]]);
    assert.deepEqual(on.lateHandled, [2, 6]);
});

test("media drop range spans evicted lifecycle events and append samples", () => {
    class SourceBuffer extends EventTarget {
        appendBuffer() {}
    }
    class MediaSource extends EventTarget {
        addSourceBuffer() { return new SourceBuffer(); }
    }
    const { page, at, media } = installProbe({ MediaSource, SourceBuffer });
    const buffer = new page.MediaSource().addSourceBuffer("video/mp4");
    const video = new page.HTMLMediaElement();
    const pipeline = page.__zeusQaMediaPipeline;
    assert.equal(pipeline.dropped_range, null);
    for (let i = 0; i < 43; i++) {
        at(i);
        buffer.appendBuffer(new Uint8Array(1));
    }
    assert.equal(pipeline.buffer_appends.length, 40);
    assert.equal(pipeline.buffer_appends_dropped, 3);
    assert.deepEqual({ ...pipeline.dropped_range }, { from_epoch_ms: 1020, to_epoch_ms: 1022 });
    for (let i = 100; i < 223; i++) {
        at(i);
        media("playing", video);
    }
    assert.equal(pipeline.events.length, 124);
    assert.equal(pipeline.dropped, 4); // Includes the event from addSourceBuffer.
    assert.equal(pipeline.dropped_events_count, 3); // Only the append samples are lost.
    assert.deepEqual({ ...pipeline.dropped_range }, { from_epoch_ms: 1000, to_epoch_ms: 1102 });
});

test("media init survives a later burst with lossless caller stack references", () => {
    const listeners = new Map();
    const { page } = installMediaProbe(true, undefined, {
        document: {
            createElement() { return new page.HTMLMediaElement(); },
            addEventListener(name, fn) { listeners.set(name, fn); },
        },
    });
    const video = runInNewContext("document.createElement('video')", page,
        { filename: "https://example.test/media-init.js" });
    listeners.get("loadedmetadata")({ isTrusted: true, target: video });
    page.video = video;
    runInNewContext(`
        function loadFromPage(depth) {
            if (depth) return loadFromPage(depth - 1);
            video.load();
        }
        ${Array.from({ length: 250 }, () => "loadFromPage(5);").join("\n")}
    `, page, { filename: "https://example.test/media-fixture.js" });
    const summary = page.__zeusQaMediaPipeline.summary;
    const rows = Array.from(summary.events);
    assert.deepEqual(rows.slice(0, 2).map(row => row.op ?? row.ev), ["media_element_created", "loadedmetadata"]);
    assert.equal(summary.init_events_preserved, 24);
    assert.equal(rows.length, 144);
    assert.equal(summary.dropped_events_count, 252 - rows.length);
    assert.equal(summary.truncated_fields_count, 0);
    assert.deepEqual(Array.from(summary.omitted_fields), []);
    const pool = page.__zeusQaCallerStacks.snapshot();
    const stacks = new Map(Array.from(pool.stacks, entry => [entry.stack_hash, entry]));
    const attributed = rows.filter(row => row.caller_source === "page_or_scriptlet");
    assert.ok(attributed.some(row => row.caller_stack === null));
    // The first two init rows are browser observations without caller attribution.
    assert.deepEqual(attributed, rows.slice(2));
    assert.ok(rows.indexOf(attributed[0]) < summary.init_events_preserved);
    assert.equal(pool.total_unique_stacks, attributed.length);
    assert.equal(page.__zeusQaCallerStacks.count(), stacks.size);
    assert.ok(Buffer.byteLength(JSON.stringify(pool.stacks)) > 64 * 1024);
    for (const row of attributed) {
        assert.match(row.caller_stack_hash, /^stk_[0-9a-f]{16}$/);
        assert.ok(row.primary_caller);
        const entry = stacks.get(row.caller_stack_hash);
        assert.ok(entry);
        assert.equal(entry.frame_count, entry.frames.length);
        if (row.caller_stack) assert.equal(JSON.stringify(row.caller_stack), JSON.stringify(entry.frames));
    }
});

// Install page hooks only after the optional document-start observer. Exercise
// each hook once from page code so a disconnected counter cannot pass parity.
function countPageBuiltins(page) {
    return runInNewContext(`
        (() => {
            const calls = { URL:0, pathname:0, push:0, split:0, keys:0, round:0, get:0, exec:0 };
            function count(owner, key) {
                const original = owner[key];
                owner[key] = function (...args) {
                    calls[key]++;
                    return Reflect.apply(original, this, args);
                };
            }
            const OriginalURL = window.URL;
            window.URL = new Proxy(OriginalURL, {
                construct(target, args, newTarget) {
                    calls.URL++;
                    return Reflect.construct(target, args, newTarget);
                }
            });
            // An own getter on the fixture's URL subclass leaves Node's shared
            // URL prototype alone while testing captured getter dispatch.
            const descriptor = Object.getOwnPropertyDescriptor(OriginalURL.prototype, "pathname");
            const get = descriptor?.get ??
                Object.getOwnPropertyDescriptor(Object.getPrototypeOf(OriginalURL.prototype), "pathname").get;
            Object.defineProperty(OriginalURL.prototype, "pathname", {
                configurable: true, get() { calls.pathname++; return Reflect.apply(get, this, []); }
            });
            count(Array.prototype, "push");
            count(String.prototype, "split");
            count(Object, "keys");
            count(Math, "round");
            count(Map.prototype, "get");
            count(RegExp.prototype, "exec");
            const url = new window.URL("https://example.test/page");
            if (url.pathname !== "/page") throw new Error("fixture pathname");
            [].push(1);
            "a/b".split("/");
            Object.keys({ a:1 });
            Math.round(1.25);
            new Map().get("fixture");
            /a/.exec("a");
            return calls;
        })()
    `, page);
}

function assertBuiltinParity(on, off) {
    assert.deepEqual(Object.entries(on), Object.entries(off));
    assert.ok(Object.values(off).every(count => count === 1));
}

test("timer observation preserves page built-in calls, IDs, callback order and thrown identity", () => {
    const run = observed => {
        const { page, at, fire } = installProbe({ URL: class PageURL extends URL {} }, "top_frame", observed);
        const calls = countPageBuiltins(page);
        const error = new Error("timer callback fixture");
        const order = [];
        function callback(tag, value) {
            assert.equal(this, page);
            order.push([tag, value]);
            if (tag === "throws") throw error;
            return value;
        }
        const zero = page.setTimeout(callback, 0, "zero", 0);
        const ten = page.setTimeout(callback, 10, "ten", 10);
        const ids = [
            page.setTimeout(callback, 249, "short", 10),
            page.setTimeout(callback, 250, "long", 20),
            page.setTimeout(callback, 300, "cleared", 30),
            page.setTimeout(callback, 350, "throws", 40),
        ];
        const clear = page.clearTimeout(ids[2]);
        const zeroResult = fire(zero);
        at(10);
        const tenResult = fire(ten);
        at(250);
        const returned = [zeroResult, tenResult, fire(ids[0]), fire(ids[1]), fire(ids[2])];
        at(350);
        assert.throws(() => fire(ids[3]), thrown => thrown === error);
        const rows = page.__zeusQaRuntimeDiag?.long_timers;
        if (observed) {
            assert.deepEqual(Array.from(rows, row => row.status), ["fired", "cleared", "fired"]);
        }
        assert.deepEqual(order, [["zero", 0], ["ten", 10], ["short", 10], ["long", 20], ["throws", 40]]);
        return { calls, behavior: { order, ids: [zero, ten, ...ids], clear, returned, error: error.message } };
    };
    const off = run(false), on = run(true);
    assertBuiltinParity(on.calls, off.calls);
    assert.deepEqual(on.behavior, off.behavior);
});

test("scriptlet wrappers and snapshot export use the document-start built-ins", () => {
    const { page } = installProbe({ URL: class PageURL extends URL {} });
    const calls = countPageBuiltins(page);
    const source = readFileSync(join(__dirname, "../../host/scriptlet_source.rs"), "utf8");
    const wrappers = source.split('let trace_fn = r#"')[1].split('"#;')[0];
    runInNewContext("const __qaVersion = 73;\n" + wrappers + `
        __qaInvoke("fixture", () => { window.fetch = () => {}; }, "fetch");
        __qaTrace.record({
            scriptlet: "fixture", phase: "mutation", status: "applied",
            request_url_hint: "https://example.test/test?private=1",
            fields: ["name"], diff: [{ path: "$.before", op: "remove", before: { type: "null" } }]
        });
    `, page);
    const events = page.__zeusQaScriptletTrace.events;
    assert.ok(Array.from(events).some(row => row.phase === "hook_installed" && row.target === "fetch"));
    const mutation = Array.from(events).find(row => row.request_url_hint === "https://example.test/test");
    assert.equal(mutation.diff[0].path, "$.before");
    assert.ok(Object.values(calls).every(count => count === 1));
});

test("media observation preserves page built-in calls, playback state, returns and exceptions", () => {
    const off = mediaLifecycleScenario(false, true);
    const on = mediaLifecycleScenario(true, true);
    const pipeline = on.pipeline;
    assert.ok(Array.from(pipeline.events).some(row => row.op === "addSourceBuffer"));
    assert.ok(Array.from(pipeline.events).some(row => row.op === "revoke_object_url"));
    assert.deepEqual(Array.from(pipeline.buffer_appends, row => [row.byte_length, row.outcome_status]), [[3, undefined], [undefined, "threw"]]);
    assertBuiltinParity(on.builtinCalls, off.builtinCalls);
    assert.deepEqual(on.behavior, off.behavior);
});

test("timer rows correlate firing, cancellation, callback arguments and the caller", () => {
    const { page, at, fire } = installProbe();
    const diag = page.__zeusQaRuntimeDiag;
    let callbackValue;
    function schedule() {
        return page.setTimeout(function (value) {
            assert.equal(this, page);
            callbackValue = value;
        }, 250, "forwarded");
    }
    const fired = schedule();
    const cleared = page.setTimeout(() => assert.fail("cleared timer fired"), 300);
    const pending = page.setTimeout(() => {}, 400);
    page.setTimeout(() => {}, 249);
    assert.equal(diag.long_timers[0].status, "pending");
    at(5);
    page.clearTimeout(cleared);
    at(270);
    fire(cleared);
    fire(fired);
    assert.equal(callbackValue, "forwarded");
    const rows = diag.long_timers;
    assert.equal(rows.length, 3);
    assert.equal(rows[0].timer_id, fired);
    assert.match(rows[0].caller, /^schedule:\d+:\d+$/);
    assert.equal(rows[0].status, "fired");
    assert.equal(rows[0].scheduled_epoch_ms, 1000);
    assert.equal(rows[0].fired_epoch_ms, 1270);
    assert.equal(rows[0].actual_delay_ms, 270);
    assert.equal(rows[1].timer_id, cleared);
    assert.equal(rows[1].status, "cleared");
    assert.equal(rows[1].cleared_epoch_ms, 1005);
    assert.equal(rows[2].timer_id, pending);
    assert.equal(rows[2].status, "pending");
});

test("short timers pass through and long timers reuse the first sanitized caller", () => {
    const nativeCalls = [];
    const { page } = installProbe({
        setTimeout(...args) {
            nativeCalls.push({ receiver: this, args });
            return nativeCalls.length;
        }
    }, "top_frame", true, countStackCaptures);
    const baseline = page.stackCaptures;
    const diag = page.__zeusQaRuntimeDiag;
    const callback = () => {};
    assert.equal(page.setTimeout(callback, 249, "argument"), 1);
    assert.equal(page.setTimeout(callback, "10"), 2);
    assert.equal(nativeCalls[0].receiver, page);
    assert.deepEqual(nativeCalls[0].args, [callback, 249, "argument"]);
    assert.equal(nativeCalls[1].args[0], callback);
    assert.equal(page.stackCaptures, baseline);
    assert.equal(diag.long_timers.length, 0);
    assert.equal(diag.dropped_long_timers_range, null);

    runInNewContext(`
        function schedule() {
            const callback = () => {};
            window.setTimeout(callback, 250);
            window.setTimeout(callback, 300);
        }
        schedule();
    `, page, { filename: "https://example.test/private" });
    assert.equal(page.stackCaptures, baseline + 1);
    const [first, second] = diag.long_timers;
    assert.match(first.caller, /^schedule:\d+:\d+$/);
    assert.equal(second.caller, first.caller);
    assert.ok(first.caller_stack.length >= 1);
    assert.equal(second.caller_stack, first.caller_stack);
    assert.equal(second.primary_caller, first.primary_caller);
    page.setTimeout(() => {}, 250);
    assert.equal(page.stackCaptures, baseline + 2);
});

test("pinned timers survive tail rotation and keep their synchronous fetch and XHR", () => {
    const fetchResult = Promise.resolve();
    const xhrResult = {};
    const error = new Error("nested callback");
    class Xhr extends EventTarget {
        open(method, url) {
            assert.equal(method, "POST");
            assert.equal(url, "/token/private?secret=query");
            assert.equal(this.send("private body"), xhrResult);
        }
        send(body) {
            assert.equal(body, "private body");
            return xhrResult;
        }
    }
    const { page, at, fire } = installProbe({
        Request,
        XMLHttpRequest: Xhr,
        fetch(input, init) {
            assert.equal(this, page);
            assert.ok(input);
            if (init) assert.equal(init.method, "PUT");
            return fetchResult;
        }
    });
    const xhr = new page.XMLHttpRequest();
    let nested;
    const initial = page.setTimeout(() => {
        assert.throws(() => fire(nested), error);
        xhr.open("POST", "/token/private?secret=query");
        for (let i = 0; i < 8; i++) {
            assert.equal(page.fetch("/api?token=secret#frag", { method: "PUT" }), fetchResult);
        }
        return "forwarded";
    }, 250);
    nested = page.setTimeout(() => {
        page.fetch(new Request("https://example.test/nested?secret", { method: "DELETE" }));
        throw error;
    }, 250);
    const callback = () => {};
    for (let i = 2; i < 1120; i++) {
        at(i);
        page.setTimeout(callback, 250);
    }
    at(1280);
    assert.equal(fire(initial), "forwarded");
    page.fetch("/outside");

    const diag = page.__zeusQaRuntimeDiag;
    const rows = diag.long_timers;
    assert.equal(diag.total_long_timers, 1120);
    assert.equal(diag.dropped_long_timers, 120);
    assert.deepEqual({ ...diag.dropped_long_timers_range }, { from_epoch_ms: 1128, to_epoch_ms: 1247 });
    assert.deepEqual(Array.from(rows, row => row.timer_id), [
        ...Array.from({ length: 128 }, (_, i) => i + 1),
        ...Array.from({ length: 872 }, (_, i) => i + 249),
    ]);
    const first = rows.find(row => row.timer_id === initial);
    assert.equal(first.triggered_requests.length, 8);
    assert.deepEqual({ ...first.triggered_requests[0] }, {
        method: "POST", url: "https://example.test/token/[redacted]", epoch_ms: 2280, t_ms: 1280,
    });
    assert.deepEqual({ ...first.triggered_requests[7] }, {
        method: "PUT", url: "https://example.test/api", epoch_ms: 2280, t_ms: 1280,
    });
    const second = rows.find(row => row.timer_id === nested);
    assert.equal(second.triggered_requests.length, 1);
    assert.deepEqual({ ...second.triggered_requests[0] }, {
        method: "DELETE", url: "https://example.test/nested", epoch_ms: 2280, t_ms: 1280,
    });
    assert.equal(rows[2].triggered_requests, undefined);
});

test("request output limits keep timer rows even when every timer starts eight requests", () => {
    const { page, fire } = installProbe({ fetch() {} });
    const path = "/" + "x".repeat(600);
    for (let i = 0; i < 256; i++) {
        fire(page.setTimeout(() => {
            for (let j = 0; j < 8; j++) page.fetch(path);
        }, 250));
    }
    const summary = page.__zeusQaRuntimeDiag.long_timers_summary;
    const rows = summary.events;
    assert.equal(rows.length, 256);
    assert.equal(rows[0].triggered_requests.length, 8);
    assert.equal(rows.at(-1).status, "fired");
    assert.equal(rows.at(-1).triggered_requests_truncated, true);
    assert.equal(summary.dropped_events_count, 0);
    assert.equal(summary.init_events_preserved, 128);
    assert.equal(summary.truncated_fields_count,
        rows.filter(row => row.triggered_requests_truncated).length);
    assert.ok(summary.omitted_fields.includes("triggered_requests"));
    const budgetedRows = rows.map(({ caller_stack_hash, primary_caller, ...row }) => row);
    assert.ok(JSON.stringify(budgetedRows).length < 192 * 1024);
});


test("page preload preserves uninstrumented async APIs and transferable delivery", async () => {
    const run = async (observed) => {
        let callback;
        const { page } = installProbe({
            MessageChannel, MessagePort, queueMicrotask,
            requestAnimationFrame(fn) { callback = fn; return 27; },
            cancelAnimationFrame() { callback = undefined; },
            flushAnimationFrame() { callback?.(16); },
        }, "top_frame", observed, String.raw`
            const originalAsyncApis = [
                [window, "requestAnimationFrame"], [window, "cancelAnimationFrame"],
                [window, "queueMicrotask"], [window, "MessageChannel"],
                [MessagePort.prototype, "postMessage"], [Promise.prototype, "then"],
                [EventTarget.prototype, "addEventListener"], [EventTarget.prototype, "removeEventListener"]
            ].map(([owner, key]) => [owner, key, Object.getOwnPropertyDescriptor(owner, key)]);
        `);
        const result = await runInNewContext(String.raw`
            (async () => {
                const identityPreserved = originalAsyncApis.every(([owner, key, before]) => {
                    const after = Object.getOwnPropertyDescriptor(owner, key);
                    return Object.keys(before).every(field => before[field] === after[field]);
                });
                const order = [];
                const target = new EventTarget();
                const sentinel = {};
                let optionReads = 0;
                let exceptionIdentity = false;
                try {
                    target.addEventListener("invalid", () => {}, {
                        get capture() { optionReads++; throw sentinel; }
                    });
                } catch (thrown) {
                    exceptionIdentity = thrown === sentinel;
                }
                const listener = { handleEvent() { order.push(this === listener ? "listener" : "bad receiver"); } };
                const addResult = target.addEventListener("work", listener, { once: true });
                target.addEventListener("work", listener);
                target.dispatchEvent(new Event("work"));
                target.dispatchEvent(new Event("work"));
                target.addEventListener("work", listener);
                const removeResult = target.removeEventListener("work", listener);
                target.dispatchEvent(new Event("work"));
                const channel = new MessageChannel();
                try {
                    const message = new Promise(resolve => channel.port2.once("message", resolve));
                    const microtaskResult = queueMicrotask(() => order.push("microtask"));
                    const buffer = new ArrayBuffer(4);
                    const postResult = channel.port1.postMessage(buffer, [buffer]);
                    order.push(buffer.byteLength);
                    order.push((await message).byteLength);
                    const cancelResult = cancelAnimationFrame(requestAnimationFrame(() => order.push("cancelled")));
                    flushAnimationFrame();
                    const frameId = requestAnimationFrame((time) => order.push(time));
                    flushAnimationFrame();
                    return JSON.stringify({
                        order, identityPreserved, frameId, exceptionIdentity, optionReads,
                        returnValues: [addResult, removeResult, microtaskResult, postResult, cancelResult].map(String)
                    });
                } finally {
                    channel.port1.close();
                    channel.port2.close();
                }
            })()
        `, Object.assign(page, { Event }));
        return JSON.parse(result);
    };
    const baseline = await run(false);
    assert.deepEqual(await run(true), baseline);
    assert.deepEqual(baseline.order, ["listener", 0, "microtask", 4, 16]);
    assert.equal(baseline.identityPreserved, true);
    assert.equal(baseline.frameId, 27);
    assert.equal(baseline.exceptionIdentity, true);
    assert.equal(baseline.optionReads, 1);
});

test("timer-only capture preserves native behavior and reports ring overflow at a zero threshold", () => {
    function run(observed) {
        let id = 0;
        const live = new Map();
        const set = (callback, delay, ...args) => {
            Number(delay);
            live.set(++id, () => callback(...args));
            return id;
        };
        const sentinel = {};
        const { page } = installProbe({
            setTimeout: set, setInterval: set,
            clearTimeout: key => live.delete(Number(key)),
            clearInterval: key => live.delete(Number(key)),
        }, "top_frame", observed);
        live.clear();
        id = 0;
        const diag = page.__zeusQaRuntimeDiag;
        if (observed) assert.equal(diag.configure("test", 0, false, 500, true), true);
        const order = [];
        const ids = [page.setTimeout((...args) => order.push(args), 0, 1, 2),
            page.setTimeout(() => order.push("ten"), 10),
            page.setTimeout(() => assert.fail("cancelled"), 16),
            page.setInterval(() => order.push("interval"), 16)];
        const cleared = page.clearTimeout(ids[2]);
        for (const key of ids) live.get(key)?.();
        const intervalCleared = page.clearInterval(ids[3]);
        let thrown;
        try { page.setTimeout(() => {}, { valueOf() { throw sentinel; } }); }
        catch (error) { thrown = error === sentinel; }
        if (observed) {
            assert.equal(diag.async_lifecycle, null);
            const rows = diag.long_timers;
            assert.deepEqual(Array.from(rows, row => [row.delay_ms, row.status]), [
                [0, "fired"], [10, "fired"], [16, "cleared"], [16, "fired"],
            ]);
            assert.equal(rows[3].timer_kind, "interval");
            assert.equal(rows[3].cleared_epoch_ms, 1000);
            const callback = () => {};
            for (let i = 0; i < 1100; i++) page.setTimeout(callback, 0);
            assert.equal(diag.long_timers.length, 1000);
            assert.deepEqual({ ...diag.captured_timers }, { total_events:1104, dropped_count:104, truncated:true });
        }
        return { order, ids, cleared, intervalCleared, thrown };
    }
    const baseline = run(false);
    assert.deepEqual(run(true), baseline);
    assert.deepEqual(baseline.order, [[1, 2], "ten", "interval"]);
    assert.equal(baseline.thrown, true);
});

test("adaptive drains retain more than 20,000 events and preserve native behavior", () => {
    // Isolate native EventTarget/MessagePort prototype changes and unhandled rejection.
    const child = spawnSync(process.execPath, ["-"], { input:`
        const { runInNewContext } = require("node:vm");
        const assert = require("node:assert/strict");
        const { MessageChannel, MessagePort } = require("node:worker_threads");
        const installProbe = ${installProbe};
        const preload = ${JSON.stringify(preload)};
        async function run(observed) {
            let rafId = 0;
            const frames = new Map();
            // Node marks worker_threads deliveries untrusted. Model the browser's
            // trusted delivery bit while retaining native clone/transfer and dispatch.
            class BrowserEvent extends Event {
                get isTrusted() { return this instanceof MessageEvent; }
            }
            const { page, fire, at } = installProbe({
                Event: BrowserEvent, AbortSignal, MessageChannel, MessagePort, queueMicrotask,
                requestAnimationFrame(callback) { frames.set(++rafId, callback); return rafId; },
                cancelAnimationFrame(id) { frames.delete(id); },
                flushRaf() { for (const fn of frames.values()) fn(16); frames.clear(); },
                runTimer: id => fire(id),
                nextRejection: () => new Promise(resolve => process.once("unhandledRejection", resolve)),
                drainAt: (time, stop = false) => {
                    at(time);
                    if (!observed) return;
                    let batch;
                    do {
                        batch = page.__zeusQaRuntimeDiag.drainAsyncLifecycle("test", 4096, stop, cursor);
                        cursor = batch.next_index;
                        rows.push(...batch.events);
                        if (batch.events.length) sizes.push(batch.events.length);
                        assert.equal(batch.dropped_count, 0);
                        assert.equal(batch.skipped, 0);
                        assert.ok(Buffer.byteLength(JSON.stringify(batch)) < 1024 * 1024 + 4096);
                    } while (batch.pending_count);
                    final = batch;
                },
            }, "top_frame", observed);
            const rows = [], sizes = [];
            let cursor = 0, final;
            if (observed) page.__zeusQaRuntimeDiag.configure("test", 0, true, 500, true);
            const value = await runInNewContext(${JSON.stringify(String.raw`
                (async () => {
                    const originalThen = Promise.prototype.then;
                    const order = [];
                    const returns = [];
                    const error = {};
                    const target = new EventTarget();
                    const ch = new MessageChannel();
                    try {
                        runTimer(setTimeout(function registerLongLived() {
                            returns.push(target.addEventListener("last", () => order.push("last")));
                        }, 0));
                        const finish = new Promise(resolve => {
                            ch.port2.onmessage = event => {
                                order.push(event.data.byteLength);
                                const id = setTimeout((first, second) => {
                                    order.push(first, second);
                                    const cancelled = requestAnimationFrame(() => order.push("cancelled"));
                                    returns.push(cancelAnimationFrame(cancelled));
                                    returns.push(requestAnimationFrame(t => { order.push(t); resolve(); }));
                                    flushRaf();
                                    throw error;
                                }, 5, "first", "second");
                                returns.push(id);
                                try { runTimer(id); } catch (thrown) { order.push(thrown === error); }
                            };
                        });
                        const callback = { handleEvent() {
                            order.push(this === callback);
                            returns.push(queueMicrotask(() => {
                                const buffer = new ArrayBuffer(8);
                                returns.push(ch.port1.postMessage(buffer, [buffer]));
                                order.push(buffer.byteLength);
                            }));
                        } };
                        returns.push(target.addEventListener("go", callback, { once:true, passive:true }));
                        target.addEventListener("go", callback);
                        returns.push(target.dispatchEvent(new Event("go")));
                        target.dispatchEvent(new Event("go"));
                        target.addEventListener("go", callback);
                        returns.push(target.removeEventListener("go", callback));
                        target.dispatchEvent(new Event("go"));
                        const captureListener = event => {
                            order.push(event.cancelable);
                            event.preventDefault();
                        };
                        target.addEventListener("captured", captureListener, { capture:true, passive:true });
                        target.addEventListener("captured", captureListener, { capture:false });
                        target.removeEventListener("captured", captureListener, { capture:true });
                        returns.push(target.dispatchEvent(new Event("captured", { cancelable:true })));
                        target.removeEventListener("captured", captureListener);
                        target.dispatchEvent(new Event("captured"));
                        let reads = 0;
                        try {
                            target.addEventListener("bad", callback, { get capture() { reads++; throw error; } });
                        } catch (thrown) { order.push(thrown === error, reads); }
                        try { ch.port1.postMessage(() => {}); } catch (thrown) { order.push(thrown.name); }
                        try { ch.port1.postMessage({ get value() { throw error; } }); }
                        catch (thrown) { order.push(thrown === error); }
                        await finish;
                        const transientOrder = [];
                        let offset = 0;
                        for (const [size, time] of [[5400,10],[480,30],[110,50],[20,70]]) {
                            for (let i = 0; i < size; i++) {
                                const sequence = offset++;
                                returns.push(queueMicrotask(() => transientOrder.push(sequence)));
                            }
                            await Promise.resolve();
                            drainAt(time);
                        }
                        // Cross a full ring rotation while the initial registration stays active.
                        for (let i = 0; i < 5050; i++) {
                            const sequence = offset++;
                            returns.push(queueMicrotask(() => transientOrder.push(sequence)));
                        }
                        await Promise.resolve();
                        drainAt(90);
                        returns.push(target.dispatchEvent(new Event("last")));
                        const rejected = nextRejection();
                        returns.push(queueMicrotask(() => Promise.reject(error)));
                        order.push((await rejected) === error, originalThen === Promise.prototype.then);
                        drainAt(100, true);
                        return { order, returns, transientOrder };
                    } finally {
                        ch.port1.close();
                        ch.port2.close();
                    }
                })()
            `)}, page);
            if (!observed) return [value];
            assert.ok(final.total_events > 33000);
            assert.equal(final.total_events, rows.length);
            assert.equal(new Set(rows.map(row => row.event_id)).size, rows.length);
            assert.equal(final.capture_completed, true);
            assert.equal(final.lossless, true);
            assert.equal(final.pending_count, 0);
            assert.equal(final.drain_rate_per_sec, rows.length * 10);
            assert.equal(final.max_dwell_ms, 20);
            assert.equal(final.drain_batches_count, sizes.length);
            assert.equal(final.max_batch_size, Math.max(...sizes));
            assert.ok(sizes.some(size => size > 1024));
            assert.ok(sizes.includes(1024));
            assert.ok(sizes.includes(256));
            const last = rows.findLast(row => row.async_kind === "event_listener" && row.phase === "executed");
            const registration = rows.find(row => row.event_id === last.registration_event_id);
            const parent = rows.find(row => row.event_id === last.registration_parent_event_id);
            assert.equal(registration.parent_event_id, parent.event_id);
            assert.equal(parent.t_ms, 0);
            assert.equal(parent.phase, "executed");
            assert.match(last.registration_caller.fn_name, /registerLongLived/);
            // Only the small initial chain is needed outside the child.
            return [value, {...final, events:rows.slice(0, 100).filter(row => row.t_ms === 0)}];
        }
        (async () => {
            const off = await run(false);
            const on = await run(true);
            assert.deepEqual(Array.from(on[0].returns), Array.from(off[0].returns));
            process.stdout.write(JSON.stringify([off, on]));
        })().catch(error => { process.stderr.write(String(error.stack)); process.exitCode = 1; });
    `, encoding:"utf8", timeout:15000 });
    assert.equal(child.status, 0, child.stderr || String(child.error));
    const [[off], [on, lifecycle]] = JSON.parse(child.stdout);
    assert.deepEqual(on, off);
    assert.deepEqual(on.order, [true, true, true, 1, "DataCloneError", true, 0, 8, "first", "second", 16, true, "last", true, true]);
    const rows = new Map(lifecycle.events.map(row => [row.event_id, row]));
    assert.equal(lifecycle.dropped_count, 0);
    assert.ok(lifecycle.unobserved_reasons.includes("native_promise_then_unpatched_use_cdp_async_stack"));
    assert.ok(lifecycle.events.some(row => row.phase === "threw" && row.async_kind === "timer"));
    assert.ok(lifecycle.events.some(row => row.phase === "cancelled" && row.async_kind === "raf"));
    let row = lifecycle.events.find(row => row.async_kind === "raf" && row.phase === "executed");
    const kinds = [];
    while (row) {
        assert.equal(row.causal_certainty, "direct");
        if (row.phase === "executed") kinds.push(row.async_kind);
        row = rows.get(row.parent_event_id);
    }
    assert.deepEqual(kinds, ["raf", "timer", "message_channel", "microtask", "event_listener"]);
});

test("async lifecycle reports dropped events and stops admitting work for an expired capture", () => {
    const pending = [];
    const { page, at } = installProbe({ queueMicrotask: callback => pending.push(callback) });
    const diag = page.__zeusQaRuntimeDiag;
    assert.equal(diag.configure("run1", 0, true, 20, false), true);
    assert.equal(diag.configure("run2", 0, true, 20, false), false);
    for (let i = 0; i < 11000; i++) page.queueMicrotask(() => {});
    for (const callback of pending) callback();
    const report = diag.async_lifecycle;
    assert.equal(report.total_events, 33000);
    assert.equal(report.events.length, 32768);
    assert.equal(report.dropped_count, 232);
    assert.equal(report.dropped_events_count, 232);
    assert.equal(report.init_events_preserved, 0);
    assert.deepEqual({ ...report.dropped_range }, { from_epoch_ms: 1000, to_epoch_ms: 1000 });
    assert.equal(report.truncated, true);
    assert.ok(report.unobserved_reasons.includes("event_listeners_require_document_start"));
    at(21);
    page.queueMicrotask(() => {});
    pending.at(-1)();
    assert.equal(diag.async_lifecycle.total_events, 33000);
    assert.equal(diag.configure("run2", 0, true, 20, false), true);
    diag.stop("run1");
    page.queueMicrotask(() => {});
    pending.at(-1)();
    assert.equal(diag.async_lifecycle.total_events, 3);
});

test("incremental batches retain the timer, microtask, dispatch and media causal chain", () => {
    const run = enabled => {
        const pending = [];
        class Target extends EventTarget {}
        const { page, at, fire, loadError, appendError } = installMediaProbe(
            true, new URL("https://example.test/neutral"), {
                EventTarget: Target, Event, queueMicrotask: callback => { pending.push(callback); },
                fetch: () => "fetch-result",
            },
        );
        const promiseThen = runInNewContext("Promise.prototype.then", page);
        const diag = page.__zeusQaRuntimeDiag;
        assert.equal(diag.configure("neutral", 0, enabled, 100, true), true);
        const order = [], returns = [], events = [];
        const target = new Target();
        const video = new page.HTMLMediaElement();
        const source = new page.MediaSource();
        const buffer = source.addSourceBuffer("video/mp4");
        const listener = event => {
            order.push("listener");
            event.preventDefault();
            returns.push(video.load());
            returns.push(buffer.appendBuffer(new Uint8Array(4)));
            video.failLoad = true;
            assert.throws(() => video.load(), error => error === loadError);
            assert.throws(() => buffer.appendBuffer(null), error => error === appendError);
            returns.push(page.fetch("https://example.test/asset?secret=discard"));
            video.setAttribute("class", "changed");
            page.__zeusQaScriptletTrace.record({ phase:"invoked", scriptlet:"fixture" });
        };
        let total = 0, batches = 0;
        const drain = () => {
            let result;
            while ((result = diag.drainAsyncLifecycle("neutral", 128))?.events.length) {
                batches++;
                events.push(...result.events);
                assert.equal(result.dropped_count, 0);
                assert.equal(result.dropped_range, null);
                assert.equal(result.truncated, false);
                total = result.total_events;
            }
        };
        const registerTimer = page.setTimeout(function registerListener() {
            order.push("register");
            returns.push(target.addEventListener("go", listener));
        }, 1);
        at(1);
        fire(registerTimer);
        drain();
        const mainTimer = page.setTimeout(function startChain() {
            order.push("timer");
            returns.push(page.queueMicrotask(function dispatchInMicrotask() {
                order.push("microtask");
                returns.push(target.dispatchEvent(new Event("go", { cancelable:true })));
            }));
        }, 5);
        at(6);
        fire(mainTimer);
        pending.shift()();
        target.removeEventListener("go", listener);
        returns.push(target.dispatchEvent(new Event("go")));
        drain();
        for (let group = 0; group < 10; group++) {
            for (let i = 0; i < 100; i++) page.queueMicrotask(() => {});
            for (const callback of pending.splice(0)) callback();
            drain();
        }
        assert.equal(runInNewContext("Promise.prototype.then", page), promiseThen);
        assert.equal(diag.async_lifecycle?.events.length ?? 0, 0);
        return { order, returns, events, total, batches };
    };
    const off = run(false), on = run(true);
    assert.deepEqual(on.order, off.order);
    assert.deepEqual(on.order, ["register", "timer", "microtask", "listener"]);
    assert.deepEqual(on.returns, off.returns);
    assert.ok(on.batches >= 20);
    assert.equal(on.events.length, on.total);
    assert.equal(new Set(on.events.map(row => row.event_id)).size, on.total);
    const byId = new Map(on.events.map(row => [row.event_id, row]));
    const parent = row => byId.get(row.parent_event_id);
    const media = on.events.find(row => row.async_kind === "media_operation" && row.op === "load");
    const listener = parent(media), dispatch = parent(listener);
    const microtask = parent(dispatch), timer = parent(microtask);
    assert.deepEqual([media, listener, dispatch, microtask, timer].map(row => row.async_kind),
        ["media_operation", "event_listener", "event_dispatch", "microtask", "timer"]);
    assert.equal(timer.delay_ms, 5);
    assert.equal(media.async_context_id, listener.async_id);
    assert.equal(listener.dispatch_event_id, dispatch.event_id);
    assert.equal(listener.dispatch_parent_event_id, microtask.event_id);
    const registered = byId.get(listener.registration_event_id);
    assert.equal(registered.phase, "registered");
    assert.equal(registered.parent_event_id, listener.registration_parent_event_id);
    assert.notEqual(listener.registration_parent_event_id, listener.dispatch_parent_event_id);
    assert.ok([media, listener, dispatch, microtask, timer].every(row => row.causal_certainty === "direct"));
    for (const [kind, op] of [
        ["media_operation", "appendBuffer"], ["network_operation", "fetch"],
        ["dom_mutation", "setAttribute"], ["scriptlet", "invoked"],
    ]) {
        const row = on.events.find(row => row.async_kind === kind && row.op === op);
        assert.equal(row.parent_event_id, listener.event_id);
        assert.equal(row.async_context_id, listener.async_id);
    }
});

test("a native drain retry preserves its unacknowledged batch across overflow", () => {
    const pending = [];
    class Target extends EventTarget {}
    const { page, at, fire } = installProbe({
        EventTarget:Target, Event, queueMicrotask: callback => pending.push(callback)
    });
    const diag = page.__zeusQaRuntimeDiag;
    assert.equal(diag.configure("capture", 0, true, 100, true), true);
    const burst = size => {
        for (let i = 0; i < size; i++) page.queueMicrotask(() => {});
        for (const callback of pending.splice(0)) callback();
    };
    burst(4);
    const first = diag.drainAsyncLifecycle("capture", 3, false, 0);
    assert.equal(first.next_index, 3);
    const target = new Target();
    fire(page.setTimeout(function registerAnchor() {
        target.addEventListener("last", () => {}, { once:true });
    }, 0));
    at(5);
    burst(10925);
    target.dispatchEvent(new Event("last"));
    const retry = diag.drainAsyncLifecycle("capture", 3, true, 0);
    assert.deepEqual(retry.events, first.events);
    const next = diag.drainAsyncLifecycle("capture", 3, true, 3);
    assert.equal(next.first_index, 3);
    assert.equal(next.skipped, next.total_events - 32768 - next.first_index - 2);
    assert.deepEqual({ ...next.dropped_range }, { from_epoch_ms: 1000, to_epoch_ms: 1005 });
    const [parent, registration] = next.events;
    const listener = diag.async_lifecycle.events.findLast(row =>
        row.async_kind === "event_listener" && row.phase === "executed");
    assert.equal(parent.async_kind, "timer");
    assert.equal(parent.t_ms, 0);
    assert.equal(registration.parent_event_id, parent.event_id);
    assert.equal(listener.registration_event_id, registration.event_id);
    assert.equal(listener.registration_parent_event_id, parent.event_id);
    assert.equal(next.lossless, false);
});
