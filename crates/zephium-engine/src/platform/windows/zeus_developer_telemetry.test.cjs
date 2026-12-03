const assert = require("node:assert/strict");
const { readFileSync } = require("node:fs");
const { join } = require("node:path");
const { test } = require("node:test");
const { runInNewContext } = require("node:vm");

const rustSource = readFileSync(join(__dirname, "zeus_developer_telemetry.rs"), "utf8");
const preload = rustSource.split('const YOUTUBE_TIMELINE_PRELOAD: &str = r#"')[1].split('"#;')[0];

function installProbe(overrides = {}) {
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
    page.window = page.top = page;
    page.history = { pushState: (_, __, url) => { page.location = new URL(url, page.location); } };
    runInNewContext(preload, page);
    return {
        page,
        at: (time) => { now = time; },
        media: (type, target) => listeners.get(type)({ isTrusted: true, target }),
        fire: (id) => timers.get(id)?.(),
    };
}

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
