const assert = require("node:assert/strict");
const { readFileSync } = require("node:fs");
const { join } = require("node:path");
const { test } = require("node:test");
const { runInNewContext } = require("node:vm");

const rustSource = readFileSync(join(__dirname, "zeus_developer_telemetry.rs"), "utf8");
const preload = rustSource.split('const YOUTUBE_TIMELINE_PRELOAD: &str = r#"')[1].split('"#;')[0];

function installProbe(overrides = {}, contextKind = "top_frame") {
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
    runInNewContext(preload, page);
    return {
        page,
        at: (time) => { now = time; },
        media: (type, target) => listeners.get(type)({ isTrusted: true, target }),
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
    assert.deepEqual({ ...trace.droppedRange }, { from_epoch_ms: 1504, to_epoch_ms: events[4].epoch_ms - 1 });
    assert.equal(JSON.stringify(trace.summary.events), JSON.stringify(trace.events));
    assert.ok(Buffer.byteLength(JSON.stringify(events.slice(3))) <= 64 * 1024);
    assert.ok(events.every(row => row.caller_source === "page_or_scriptlet" && /^pageCaller:/.test(row.caller)));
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
    assert.deepEqual({ ...trace.droppedRange }, { from_epoch_ms: 1200, to_epoch_ms: 1400 });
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
    assert.equal(overhead.total_ms, 796 / 8);
    assert.equal(overhead.max_call_ms, 1 / 8);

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
    for (const [stack, source] of [
        ["Error\n    at __traceCaller (observer.js:1:1)\n    at Reflect.apply (observer.js:2:1)\n" +
            "    at Proxy.apply (observer.js:3:1)\n    at Object.__qaWrapFetch (observer.js:4:1)\n" +
            "    at __qaOutcome (observer.js:5:1)", "observer_filtered_out"],
        [undefined, "unknown"],
    ]) {
        const { page } = installProbe({ Error: class { constructor() { this.stack = stack; } } });
        page.__zeusQaScriptletTrace.record({ scriptlet: "sample", phase: "registered" });
        const [row] = page.__zeusQaScriptletTrace.events;
        assert.equal(row.caller, null);
        assert.equal(row.caller_source, source);
    }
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

test("scriptlet diffs summarize adds, removals and nested replacements", () => {
    const { page } = installProbe();
    const trace = page.__zeusQaScriptletTrace;
    const before = { gone: true, list: [1], unchanged: { value: "same" } };
    const after = { added: null, list: [2], unchanged: { value: "same" } };
    const result = JSON.parse(JSON.stringify(trace.diffValues(before, after)));
    assert.deepEqual(result, {
        status: "applied", changed_count: 3, diff_truncated: false,
        diff: [
            { path: "$.gone", op: "remove", before: { type: "boolean", preview: "true" }, after: null },
            { path: "$.list[0]", op: "replace", before: { type: "number", preview: "1" }, after: { type: "number", preview: "2" } },
            { path: "$.added", op: "add", before: null, after: { type: "null" } },
        ],
    });
    assert.deepEqual(JSON.parse(JSON.stringify(trace.diffValues(before, structuredClone(before)))), {
        status: "no_change", diff: [], diff_truncated: false, changed_count: 0,
    });
});

test("scriptlet diffs handle cycles, preserve shared paths, and report the depth limit", () => {
    const { page } = installProbe();
    const trace = page.__zeusQaScriptletTrace;
    const a = { child: { value: 1 } };
    const b = { child: { value: 1 } };
    a.self = a;
    b.self = b;
    a.second = a.child;
    b.second = b.child;
    assert.equal(trace.diffValues(a, b).status, "no_change");
    b.child.value = 2;
    assert.deepEqual(Array.from(trace.diffValues(a, b).diff, row => row.path), ["$.child.value", "$.second.value"]);
    b.self = b.child;
    assert.equal(trace.diffValues(a, b).changed_count, 3);
    const deep = value => ({ a: { b: { c: { d: { value } } } } });
    const limited = trace.diffValues(deep(1), deep(2));
    assert.equal(limited.status, "skipped");
    assert.equal(limited.diff_truncated, true);
    assert.equal(limited.diff.length, 0);
});

test("scriptlet recordDiff redacts before storage and retains the bounded outcome and request hint", () => {
    const { page } = installProbe();
    const trace = page.__zeusQaScriptletTrace;
    const after = { nested: { authToken: "private", session: "opaque" }, url: "https://user:pass@example.test" };
    // Put sensitive values on both sides of an inspected path.
    const before = { nested: { authToken: "original" } };
    for (let i = 0; i < 26; i++) after["k" + i] = "a".repeat(100);
    trace.recordDiff("sample", "player", "patch", before, after, {
        request_url_hint: "https://user:pass@example.test/api?token=private#frag",
        request_method: "m-search",
        request_id: "42.1",
        reason: "payload changed",
    });
    const [row] = trace.events;
    assert.equal(row.phase, "mutation");
    assert.equal(row.status, "applied");
    assert.equal(row.changed_count, 29);
    assert.equal(row.diff.length, 24);
    assert.equal(row.diff_truncated, true);
    assert.equal(row.diff[0].path, "$.nested.authToken");
    assert.equal(row.diff[0].before.preview, "[redacted]");
    assert.equal(row.diff[0].after.preview, "[redacted]");
    assert.equal(row.diff[1].after.preview, "[redacted]");
    assert.equal(row.diff[2].after.preview, "[redacted]");
    assert.equal(row.diff[3].after.preview.length, 80);
    assert.equal(row.request_url_hint, "https://example.test/api");
    assert.equal(row.request_method, "M-SEARCH");
    assert.equal(row.request_id, "42.1");
    assert.equal(row.reason, "payload changed");
    const limited = trace.diffValues(before, after, 1);
    assert.equal(limited.diff.length, 1);
    assert.equal(limited.changed_count, 29);
    assert.equal(limited.diff_truncated, true);

    trace.recordDiff("sample", "player", "patch", before, before);
    assert.equal(trace.events.at(-1).status, "no_change");
    let accessed = false;
    const accessor = { get dangerous() { accessed = true; } };
    trace.recordDiff("sample", "player", "patch", {}, accessor);
    assert.equal(trace.events.at(-1).status, "failed");
    assert.equal(trace.events.at(-1).changed_count, null);
    assert.equal(accessed, false);

    for (let i = 0; i < 120; i++) {
        trace.recordDiff("sample", "player", "patch", before, after);
    }
    assert.ok(trace.dropped > 2);
    assert.equal(trace.events.length + trace.dropped, 123);
    assert.ok(JSON.stringify(trace.events).length < 66 * 1024);

    trace.recordDiff("sample", "authToken", "set", "opaque", "replacement");
    const [root] = trace.events.at(-1).diff;
    assert.equal(root.path, "$");
    assert.equal(root.before.preview, "[redacted]");
    assert.equal(root.after.preview, "[redacted]");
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

test("generic hook installation and asynchronous outcomes have distinct timestamps", async () => {
    const source = readFileSync(join(__dirname, "../../host/scriptlet_source.rs"), "utf8");
    const wrappers = source.split('let trace_fn = r#"')[1].split('"#;')[0];
    async function run(observed) {
        const { page, at } = installProbe();
        runInNewContext(String.raw`
            class Response {
                get url() { return "https://example.test/api/item?private=ignored"; }
                json() { return Promise.resolve(this.payload); }
            }
        `, page);
        const install = String.raw`(() => {
            const original = Response.prototype.json;
            window.expectedError = new Error("fixture");
            let calls = 0;
            Response.prototype.json = function (...args) {
                const index = ++calls;
                return window.returnedPromise = Reflect.apply(original, this, args).then(payload => {
                    if (index === 1) return window.replacement = { ...payload, label: "updated" };
                    if (index === 3) throw window.expectedError;
                    if (index === 4) {
                        payload.label = "mutated";
                        window.mutated = payload;
                    }
                    return payload;
                });
            };
            const parse = JSON.parse;
            JSON.parse = function (...args) {
                const value = Reflect.apply(parse, this, args);
                if (value.label === "original") value.label = "updated";
                return value;
            };
        })`;
        at(5);
        runInNewContext(observed
            ? "const __qaVersion = 42;\n" + wrappers + "\n__qaInvoke('fixture', " + install + ");"
            : install + "();", page);
        const outcomes = [];
        for (let index = 0; index < 4; index++) {
            at(20 + index * 10);
            const promise = runInNewContext(String.raw`
                (function callResponse() {
                    const response = new Response();
                    response.payload = { label: "original" };
                    return response.json();
                })()
            `, page);
            assert.equal(promise, page.returnedPromise);
            at(25 + index * 10);
            try {
                const value = await promise;
                if (index === 0) assert.equal(value, page.replacement);
                if (index === 3) assert.equal(value, page.mutated);
                outcomes.push(value.label);
            }
            catch (error) {
                assert.equal(error, page.expectedError);
                outcomes.push("failed");
            }
        }
        at(60);
        outcomes.push(runInNewContext('JSON.parse(\'{"label":"original"}\').label', page));
        return { outcomes, events: Array.from(page.__zeusQaScriptletTrace.events) };
    }
    const { outcomes, events } = await run(true);
    assert.deepEqual(outcomes, ["updated", "original", "failed", "mutated", "updated"]);
    assert.deepEqual(outcomes, (await run(false)).outcomes);
    const installs = events.filter(row => row.phase === "hook_installed");
    assert.deepEqual(installs.map(row => row.target), ["JSON.parse", "Response.prototype.json"]);
    assert.ok(installs.every(row => row.status === "installed" && row.op === "install_hook"
        && row.started_epoch_ms === 1005 && row.finished_epoch_ms === 1005 && row.rule_version === 42));
    assert.equal(events.some(row => row.phase === "mutation"), false);
    const handlers = events.filter(row => row.phase === "handler_executed");
    assert.deepEqual(handlers.map(row => row.status), ["applied", "partial", "failed", "applied", "applied"]);
    assert.deepEqual(handlers.map(row => row.epoch_ms), [1020, 1030, 1040, 1050, 1060]);
    assert.deepEqual(handlers.map(row => row.finished_epoch_ms), [1025, 1035, 1045, 1055, 1060]);
    assert.deepEqual(handlers.map(row => row.duration_ms), [5, 5, 5, 5, 0]);
    assert.ok(handlers.slice(0, 4).every(row => row.request_url_hint === "https://example.test/api/item"));
    assert.equal(handlers[0].observation_scope, "async_return_value");
    assert.equal(handlers[0].observability_reason, "async_response_replaced");
    assert.equal(handlers[0].return_changed, true);
    assert.equal(handlers[0].target_changed, null);
    assert.equal(handlers[0].diff[0].path, "return.label");
    assert.equal(handlers[0].diff[0].after.preview, "updated");
    assert.match(handlers[0].caller, /^callResponse:/);
    assert.equal(handlers[0].caller_source, "page_or_scriptlet");
    assert.equal(handlers[1].changed_count, 0);
    assert.equal(handlers[3].observation_scope, "async_return_value");
    assert.equal(handlers[3].diff[0].path, "return.label");
    assert.equal(handlers[3].diff[0].after.preview, "mutated");
    assert.equal(handlers[4].diff[0].path, "return.label");
    assert.equal(handlers[4].request_url_hint, null);
    assert.ok(handlers.every(row => row.request_id === null));
});

test("handler observation separates argument, receiver and return diffs and reports incomplete values", async () => {
    const { page } = installProbe({ ReadableStream });
    const source = readFileSync(join(__dirname, "../../host/scriptlet_source.rs"), "utf8");
    const wrappers = source.split('let trace_fn = r#"')[1].split('"#;')[0];
    const original = runInNewContext("const __qaVersion = 42;\n" + wrappers + String.raw`
        const resultStream = new ReadableStream();
        __qaInvoke('sample', () => {
            window.fetch = function (object) {
                if (object) { object.flag = true; return object; }
                return window.returnedPromise = Promise.resolve(resultStream);
            };
            window.XMLHttpRequest = function () {};
            // Install a base method before the separate receiver hook is registered.
            XMLHttpRequest.prototype.send = function () {};
            const parse = JSON.parse;
            JSON.parse = function (text) {
                const value = parse(text);
                return value.replace ? { ...value, flag: true } : value;
            };
        });
        __qaInvoke('receiver', () => {
            XMLHttpRequest.prototype.send = function () { this.flag = true; };
        });
        const arg = { flag: false };
        const argResult = fetch(arg);
        if (argResult !== arg || !arg.flag) throw new Error("argument identity changed");
        const xhr = new XMLHttpRequest();
        xhr.flag = false;
        xhr.send();
        JSON.parse('{"replace":true}');
        JSON.parse('{"shallow":true,"a":{"b":{"c":{"d":{"value":1}}}}}');
        fetch();
    `, page);
    assert.equal(original, page.returnedPromise);
    const stream = await original;
    assert.ok(stream instanceof ReadableStream);
    assert.equal(stream.locked, false);
    const calls = Array.from(page.__zeusQaScriptletTrace.events)
        .filter(row => row.phase === "handler_executed" && row.op === "call");
    assert.deepEqual(calls.map(row => [row.status, row.observation_scope]), [
        ["applied", "argument"], ["applied", "target_object"], ["applied", "return_value"],
        ["partial", "multiple"], ["unknown", "unobservable"],
    ]);
    assert.deepEqual(calls.slice(0, 3).map(row => Array.from(row.diff, diff => diff.path)), [
        ["arg[0].flag"], ["target.flag"], ["return.flag"],
    ]);
    assert.deepEqual(calls.slice(0, 3).map(row => [row.arg_changed, row.target_changed, row.return_changed]), [
        [true, null, null], [null, true, null], [false, null, true],
    ]);
    assert.equal(calls[3].observability_reason, "depth_limit_reached");
    assert.equal(calls[3].return_changed, null);
    assert.equal(calls[4].observability_reason, "opaque_stream");
});

test("generic hooks preserve setter and network calls while reporting only observed request hints", () => {
    const source = readFileSync(join(__dirname, "../../host/scriptlet_source.rs"), "utf8");
    const wrappers = source.split('let trace_fn = r#"')[1].split('"#;')[0];
    const { page } = installProbe();
    runInNewContext(String.raw`
        class XMLHttpRequest {
            open(method, url) { this.opened = [method, url]; }
            send(body) { return body; }
        }
        window.fetch = function (input, init) { return [this, input, init]; };
    `, page);
    const effects = runInNewContext("const __qaVersion = 7;\n" + wrappers + String.raw`
        __qaInvoke("fixture", () => {
            const fetch = window.fetch;
            window.fetch = function (...args) { return Reflect.apply(fetch, this, args); };
            const send = XMLHttpRequest.prototype.send;
            XMLHttpRequest.prototype.send = function (...args) { return Reflect.apply(send, this, args); };
            Object.defineProperty(window, "sample", {
                configurable: true,
                set(value) { this.setterValue = value; }
            });
        }, "sample");
        (() => {
            const xhr = new XMLHttpRequest();
            const value = { label: "marker" };
            window.sample = value;
            xhr.open("PATCH", "/api/item?ignore=1");
            const url = new URL("https://example.test/fetch?ignore=1");
            const init = { method: "PUT" };
            const [receiver, input, options] = window.fetch(url, init);
            return [window.setterValue === value, xhr.send(value) === value,
                new XMLHttpRequest().send(value) === value,
                receiver === window && input === url && options === init];
        })();
    `, page);
    assert.deepEqual(Array.from(effects), [true, true, true, true]);
    const calls = Array.from(page.__zeusQaScriptletTrace.events).filter(row => row.phase === "handler_executed");
    assert.deepEqual(calls.map(row => [row.target, row.op, row.request_url_hint, row.request_method]), [
        ["window.sample", "set", null, null],
        ["fetch", "call", "https://example.test/fetch", "PUT"],
        ["XMLHttpRequest.prototype.send", "call", "https://example.test/api/item", "PATCH"],
        ["XMLHttpRequest.prototype.send", "call", null, null],
    ]);
    assert.ok(calls.every(row => row.request_id === null));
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

test("appendBuffer totals retain the active session and media instance", () => {
    class SourceBuffer extends EventTarget {
        appendBuffer() {}
    }
    class MediaSource extends EventTarget {
        addSourceBuffer() { return new SourceBuffer(); }
    }
    const { page, at, media } = installProbe({ MediaSource, SourceBuffer });
    const source = new page.MediaSource();
    const buffer = source.addSourceBuffer("video/mp4");
    const video = new page.HTMLMediaElement();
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
    assert.equal(rows[0].chunk_count, 2);
    assert.equal(rows[0].byte_length, 3);
    assert.equal(rows[0].first_epoch_ms, 1010);
    assert.equal(rows[0].last_epoch_ms, 1020);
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
    assert.equal(pipeline.events.length, 120);
    assert.equal(pipeline.dropped, 4); // Includes the event from addSourceBuffer.
    assert.deepEqual({ ...pipeline.dropped_range }, { from_epoch_ms: 1000, to_epoch_ms: 1102 });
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
    let stackCaptures = 0;
    const nativeCalls = [];
    const { page } = installProbe({
        Error: class {
            get stack() {
                stackCaptures++;
                return "Error\n    at schedule (https://example.test/private:12:9)";
            }
        },
        setTimeout(...args) {
            nativeCalls.push({ receiver: this, args });
            return nativeCalls.length;
        }
    });
    const diag = page.__zeusQaRuntimeDiag;
    const callback = () => {};
    assert.equal(page.setTimeout(callback, 249, "argument"), 1);
    assert.equal(page.setTimeout(callback, "10"), 2);
    assert.equal(nativeCalls[0].receiver, page);
    assert.deepEqual(nativeCalls[0].args, [callback, 249, "argument"]);
    assert.equal(nativeCalls[1].args[0], callback);
    assert.equal(stackCaptures, 0);
    assert.equal(diag.long_timers.length, 0);
    assert.equal(diag.dropped_long_timers_range, null);

    page.setTimeout(callback, 250);
    page.setTimeout(callback, 300);
    assert.notEqual(nativeCalls[2].args[0], callback);
    assert.equal(stackCaptures, 1);
    assert.deepEqual(Array.from(diag.long_timers, row => row.caller), ["schedule:12:9", "schedule:12:9"]);
    page.setTimeout(() => {}, 250);
    assert.equal(stackCaptures, 2);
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
    const rows = page.__zeusQaRuntimeDiag.long_timers;
    assert.equal(rows.length, 256);
    assert.equal(rows[0].triggered_requests.length, 8);
    assert.equal(rows.at(-1).status, "fired");
    assert.equal(rows.at(-1).triggered_requests_truncated, true);
    assert.ok(JSON.stringify(rows).length < 192 * 1024);
});
