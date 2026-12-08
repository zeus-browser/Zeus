//! Fixed main-document probe for the explicitly authorized Zeus QA full mode.

use std::hash::{BuildHasher, RandomState};
#[cfg(feature = "zeus-qa-trace")]
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::LazyLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Map, Value};
use webview2_com::CallDevToolsProtocolMethodCompletedHandler;
use windows_core::HSTRING;
use wry::WebViewExtWindows;
use zephium_core::time::json_u64_ms;

const MAX_REPLY_BYTES: usize = 256 * 1024;
const MAX_PATH_LENGTH: usize = 512;
const MAX_TIMELINE_EVENTS: usize = 160;
const MAX_MEDIA_PIPELINE_EVENTS: usize = 120;
const MAX_MEDIA_INIT_EVENTS: usize = 24;
pub(super) const MAX_SCRIPTLET_TRACE_EVENTS: usize = 32 + 48 + 32 + 64 + 120;
// Work chrome embeds pretty JSON in a Work objective (8 KiB), alongside
// the tab context, numeric summary, and the person's diagnostic request.
const MAX_PRETTY_TELEMETRY_BYTES: usize = 32 * 1024;

#[cfg(feature = "zeus-qa-trace")]
pub(crate) const YOUTUBE_TIMELINE_PRELOAD: &str = r#"(() => {
    "use strict";
    if (location.protocol !== "http:" && location.protocol !== "https:") return;
    let contextKind = "unknown";
    try { contextKind = window === window.top ? "top_frame" : "subframe"; } catch {}

    // Capture the observer's intrinsics before page scripts can replace them.
    const __uncurry = fn => Function.prototype.call.bind(fn);
    const __traceApply = Reflect.apply;
    const __traceDescriptor = Object.getOwnPropertyDescriptor;
    const __traceDefine = Object.defineProperty;
    const __traceHasOwn = Object.hasOwn;
    const __traceFreeze = Object.freeze;
    const __getPrototype = Object.getPrototypeOf;
    const __keys = Object.keys;
    const __same = Object.is;
    const __Object = Object;
    const __Array = Array;
    const __isArray = Array.isArray;
    const __Proxy = Proxy;
    const __String = String;
    const __Number = Number;
    const __finite = Number.isFinite;
    const __safeInteger = Number.isSafeInteger;
    const __round = Math.round;
    const __min = Math.min;
    const __max = Math.max;
    const __random = Math.random;
    const __numberString = __uncurry(Number.prototype.toString);
    const __arrayPush = __uncurry(Array.prototype.push);
    const __arrayJoin = __uncurry(Array.prototype.join);
    const __arrayIndexOf = __uncurry(Array.prototype.indexOf);
    const __arrayIncludes = __uncurry(Array.prototype.includes);
    const __arrayShift = __uncurry(Array.prototype.shift);
    const __arraySort = __uncurry(Array.prototype.sort);
    const __arraySome = __uncurry(Array.prototype.some);
    const __arrayEvery = __uncurry(Array.prototype.every);
    const __slice = __uncurry(String.prototype.slice);
    const __stringIndexOf = __uncurry(String.prototype.indexOf);
    // All separators are literal and nonempty. Avoid split's @@split lookup.
    const __split = (value, separator, limit = Infinity) => {
        const parts = [];
        let start = 0;
        while (parts.length < limit) {
            const end = __stringIndexOf(value, separator, start);
            __arrayPush(parts, end === -1 ? __slice(value, start) : __slice(value, start, end));
            if (end === -1) break;
            start = end + separator.length;
        }
        return parts;
    };
    const __upper = __uncurry(String.prototype.toUpperCase);
    const __lower = __uncurry(String.prototype.toLowerCase);
    const __startsWith = __uncurry(String.prototype.startsWith);
    const __exec = __uncurry(RegExp.prototype.exec);
    const __global = __uncurry(__traceDescriptor(RegExp.prototype, "global").get);
    const __test = (pattern, value) => __exec(pattern, value) !== null;
    // Observer replacements are literal and their global patterns consume characters.
    // Calling native String#replace with a RegExp would look up @@replace and exec.
    const __replace = (value, pattern, replacement) => {
        let result = "", end = 0;
        const global = __global(pattern);
        for (let match; (match = __exec(pattern, value));) {
            result += __slice(value, end, match.index) + replacement;
            end = match.index + match[0].length;
            if (!global) break;
        }
        return result + __slice(value, end);
    };
    const __Map = Map;
    const __Set = Set;
    const __WeakMap = WeakMap;
    const __WeakSet = WeakSet;
    const __traceMapGet = __uncurry(Map.prototype.get);
    const __traceMapSet = __uncurry(Map.prototype.set);
    const __traceMapHas = __uncurry(Map.prototype.has);
    const __traceMapDelete = __uncurry(Map.prototype.delete);
    const __mapKeys = __uncurry(Map.prototype.keys);
    const __mapNext = __uncurry(__getPrototype(__mapKeys(new __Map())).next);
    const __mapSize = __uncurry(__traceDescriptor(Map.prototype, "size").get);
    const __mapForEach = __uncurry(Map.prototype.forEach);
    const __traceSetHas = __uncurry(Set.prototype.has);
    const __traceWeakGet = __uncurry(WeakMap.prototype.get);
    const __traceWeakHas = __uncurry(WeakMap.prototype.has);
    const __traceWeakSet = __uncurry(WeakMap.prototype.set);
    const __traceWeakDelete = __uncurry(WeakMap.prototype.delete);
    const __traceWeakSetAdd = __uncurry(WeakSet.prototype.add);
    const __traceWeakSetHas = __uncurry(WeakSet.prototype.has);
    // Array copying methods can consult a page-defined constructor/@@species even
    // when called through a pristine reference. These inputs use indexed traversal.
    const __arraySlice = (rows, start = 0, end = rows.length) =>
        __snap({ length: __max(0, __min(end, rows.length) - start) }, (_, i) => rows[start + i]);
    const __arrayMap = (rows, fn) => __snap({ length: rows.length }, (_, i) => fn(rows[i], i));
    const __arrayFlatMap = (rows, fn) => {
        const result = [];
        for (let i = 0; i < rows.length; i++) {
            const items = fn(rows[i]);
            for (let j = 0; j < items.length; j++) __arrayPush(result, items[j]);
        }
        return result;
    };
    const __arrayFilter = (rows, fn) => __arrayFlatMap(rows, item => fn(item) ? [item] : []);
    const __removeAt = (rows, at) => {
        for (let i = at + 1; i < rows.length; i++) rows[i - 1] = rows[i];
        rows.length--;
    };
    const __mapRows = (map, fn) => {
        const rows = [];
        __mapForEach(map, (value, key) => __arrayPush(rows, fn(value, key)));
        return rows;
    };
    const __concat = (...lists) => __arrayFlatMap(lists, rows => rows);
    const __snap = ({ length }, fn) => {
        const rows = [];
        for (let i = 0; i < length; i++) __arrayPush(rows, fn(undefined, i));
        return rows;
    };
    const __json = JSON.stringify;
    const __setPrototype = Object.setPrototypeOf;
    // Budget accounting serializes observer-owned data. A prototype-free copy
    // also keeps JSON.stringify from consulting page-installed toJSON methods.
    const __jsonData = value => {
        if (value === null || typeof value !== "object") return value;
        const copy = __isArray(value) ? __setPrototype([], null) : { __proto__: null };
        const keys = __keys(value);
        for (let i = 0; i < keys.length; i++) {
            const key = keys[i];
            copy[key] = __jsonData(value[key]);
        }
        return copy;
    };
    const __stringify = value => __json(__jsonData(value));
    const __elapsed = performance.now.bind(performance);
    const __origin = performance.timeOrigin;
    const includeDroppedEpoch = (range, epoch) => {
        if (!range) return { from_epoch_ms:epoch, to_epoch_ms:epoch };
        range.from_epoch_ms = __min(range.from_epoch_ms, epoch);
        range.to_epoch_ms = __max(range.to_epoch_ms, epoch);
        return range;
    };
    const __traceUrlConstructor = URL;
    const __getter = (prototype, key) => {
        for (let owner = prototype; owner; owner = __getPrototype(owner)) {
            const descriptor = __traceDescriptor(owner, key);
            if (descriptor) return descriptor.get;
        }
    };
    const __traceUrlGetter = key => __getter(__traceUrlConstructor.prototype, key);
    const __isPrototypeOf = __uncurry(Object.prototype.isPrototypeOf);
    const __readGetter = (get, object, key) => get
        ? __traceApply(get, object, []) : __traceDescriptor(object, key)?.value;
    const __traceUrlProtocol = __traceUrlGetter("protocol");
    const __traceUrlHost = __traceUrlGetter("host");
    const __traceUrlPathname = __traceUrlGetter("pathname");
    const __traceUrlOrigin = __traceUrlGetter("origin");
    const __traceUrlHref = __traceUrlGetter("href");
    const __isHttpUrl = url => {
        const protocol = __traceApply(__traceUrlProtocol, url, []);
        return protocol === "http:" || protocol === "https:";
    };
    const __stackError = Error;
    const __stackFunctionPrototype = Function.prototype;
    const __stackObjectPrototype = Object.prototype;
    const __traceSecretKey = /cookie|token|auth|secret|password|passwd|session|bearer|api[_ -]?key|credential/i;
    const __traceCredentials = /[:][/][/]|[?#]|eyJ[\w-]+\.[\w-]+\.|sapisid|(?:^|\W)(?:h|s)sid\s*=|bearer\s+\S|(?:auth\w*|session)\s*[:=]/i;
    const __traceClean = (value, limit) => __replace(__replace(__slice(value, 0, limit), /[\x00-\x1f\x7f]/g, " "), /[\uD800-\uDFFF]/gu, "\uFFFD");
    const __traceText = (value, limit = 120) => {
        if (typeof value !== "string") return null;
        if (__test(/cookie|token|passw(?:ord|d)|secret|credential|authorization|bearer|session[_-]?id|api[_ -]?key|eyJ[\w-]+\.[\w-]+\./i, value)
            || __test(__traceCredentials, value)) return "[redacted]";
        return __traceClean(value, limit);
    };
    const __tracePath = path => __test(__traceCredentials, path) || (__test(__traceSecretKey, path) && __test(/[=:]/, path))
        ? "[redacted]" : __traceClean(path, 128);
    const __traceId = value => typeof value === "string" && __test(/^[A-Za-z0-9._:-]{1,128}$/, value)
        && __traceText(value) !== "[redacted]" ? value : null;
    const __traceMethod = value => typeof value === "string" && __test(/^[A-Za-z0-9!#$%&'*+.^_\x60|~-]{1,16}$/, value)
        ? __upper(value) : null;
    const __traceUrlPath = pathname => {
        let privateTail = false;
        return __arrayJoin(__arrayMap(__split(pathname, "/"), segment => {
            const part = __split(segment, ";", 1)[0];
            if (privateTail) return "[redacted]";
            privateTail = __test(/^(tokens?|access_token|refresh_token|id_token|api-key|apikey|password|reset-password|authorization)$/i, part);
            return __test(/^eyJ[^.]*\.[^.]*\./, part) ? "[redacted]" : part;
        }), "/");
    };
    const __traceUrl = value => {
        if (typeof value !== "string") return null;
        try {
            const url = new __traceUrlConstructor(value);
            if (!__isHttpUrl(url)) return null;
            const hint = __traceApply(__traceUrlOrigin, url, []) + __traceUrlPath(__traceApply(__traceUrlPathname, url, []));
            return hint.length <= 160 ? hint : null;
        } catch { return null; }
    };
    const __traceType = value => value === null ? "null" : __isArray(value) ? "array" : typeof value;
    const __traceSummary = (value, secret) => {
        if (typeof value?.type !== "string"
            || !__test(/^(?:null|array|object|string|number|boolean|undefined|bigint|symbol|function|preview)$/, value.type)) return null;
        const summary = { type: value.type };
        if (__safeInteger(value.len) && value.len >= 0) summary.len = value.len;
        if (secret) summary.preview = "[redacted]";
        else if (typeof value.preview === "string") summary.preview = __traceText(value.preview, 80);
        return __traceFreeze(summary);
    };
    const __traceUnobserved = Symbol("unobserved");
    const __traceIncompleteObjects = new __WeakSet();
    const __traceSnapshots = new __WeakMap();
    const __traceReference = value => value !== null && (typeof value === "object" || typeof value === "function");
    const __traceOpaque = "proxy_or_exotic_unobservable";

    const costs = {
        wrapper: { calls: 0, ms: 0 }, snapshot: { calls: 0, ms: 0 },
        diff: { calls: 0, ms: 0 }, record: { calls: 0, ms: 0 }
    };
    let current = null, maxCallMs = 0, aggregatedHits = 0;
    const __traceCharge = now => {
        if (!current) return;
        const ms = now - current.since;
        if (__finite(ms) && ms >= 0) {
            current.cost.ms += ms;
            current.root.ms += ms;
        }
    };
    const __traceMeasure = (kind, fn) => {
        const cost = typeof kind === "string" && __traceHasOwn(costs, kind) ? costs[kind] : null;
        if (!cost) return fn();
        const previous = current;
        const now = __elapsed();
        __traceCharge(now);
        const scope = { cost, since: now, root: previous?.root ?? { ms: 0 } };
        current = scope;
        cost.calls++;
        try { return fn(); }
        finally {
            const end = __elapsed();
            __traceCharge(end);
            current = previous;
            if (previous) previous.since = end;
            else maxCallMs = __max(maxCallMs, scope.root.ms);
        }
    };
    // Exclude the original page/scriptlet call. Reentrant observer calls still
    // enter their own measured scope while this measurement is suspended.
    const __traceDelegate = (fn, receiver, args) => {
        const previous = current;
        if (!previous) return __traceApply(fn, receiver, args);
        __traceCharge(__elapsed());
        current = null;
        try { return __traceApply(fn, receiver, args); }
        finally {
            previous.since = __elapsed();
            current = previous;
        }
    };
    const __traceSnapshot = (value, ownedArray = false) => __traceMeasure("snapshot", () => {
        let reason = null;
        const omit = why => {
            // Prefer an explicit safety gap to a size limit elsewhere in the snapshot.
            if (!reason || why === __traceOpaque || why === "accessor_or_proxy_skipped") reason = why;
            return __traceUnobserved;
        };
        const leaf = item => __traceReference(item) ? omit(__traceOpaque)
            : typeof item === "symbol" ? omit("uninspectable_value")
            : typeof item === "string" && item.length > 4096 ? omit("string_limit_reached") : item;
        // The only traversed input is a rest array allocated by snapshotArguments.
        // Even a plain-looking external object can be a Proxy; no reflection is safe on it.
        let copy;
        if (ownedArray) {
            copy = [];
            copy.length = value.length;
            for (let i = 0; i < __min(value.length, 96); i++) {
                const desc = __traceDescriptor(value, i);
                if (!desc) continue;
                const item = __traceHasOwn(desc, "value")
                    ? leaf(desc.value) : omit("accessor_or_proxy_skipped");
                __traceDefine(copy, i, { __proto__: null, value: item, enumerable: true });
            }
            if (value.length > 96) {
                omit("entry_limit_reached");
                __traceWeakSetAdd(__traceIncompleteObjects, copy);
            }
        } else copy = leaf(value);
        const snapshot = __traceFreeze({ reason });
        __traceWeakSet(__traceSnapshots, snapshot, copy);
        return snapshot;
    });
    const __traceCompare = (before, after, root = "$", limit = 24) => __traceMeasure("diff", () => {
        const unknown = { status: "unknown", diff: [], diff_truncated: true, changed_count: 0,
            reason: __traceOpaque, comparable: false };
        // Lookup uses identity only. A forged snapshot has no trusted contents.
        if (!__traceWeakHas(__traceSnapshots, before) || !__traceWeakHas(__traceSnapshots, after)) return unknown;
        const coverage = { comparable: false };
        const diff = __traceDiffValues(__traceWeakGet(__traceSnapshots, before),
            __traceWeakGet(__traceSnapshots, after), limit, coverage, typeof root === "string" ? root : "$");
        const reason = before.reason ?? after.reason ?? (diff.diff_truncated ? "diff_limit_reached" : null);
        const comparable = coverage.comparable || diff.changed_count > 0;
        return { ...diff, status: diff.changed_count ? "applied" : reason ? comparable ? "partial" : "unknown" : "no_change",
            diff_truncated: !!reason, reason, comparable };
    });
    const diffValues = (before, after, maxEntries) => {
        const { reason, comparable, ...diff } = __traceCompare(__traceSnapshot(before), __traceSnapshot(after), "$", maxEntries);
        return reason ? { ...diff, changed_count: comparable ? diff.changed_count : null, observability_reason: reason } : diff;
    };
    const __traceDiffValues = (before, after, maxEntries = 24, coverage, root) => {
        const diff = [];
        const limit = __safeInteger(maxEntries) ? __max(0, __min(24, maxEntries)) : 24;
        const absent = Symbol("absent");
        let changedCount = 0;
        const summarize = (value, secret) => {
            if (value === absent) return null;
            const type = __traceType(value);
            const summary = { type };
            if (type === "array" || type === "string") summary.len = value.length;
            if (__arrayIncludes(["string", "number", "boolean", "bigint"], type)) summary.preview = __String(value);
            return __traceSummary(summary, secret);
        };
        const compare = (left, right, path) => {
            if (left === __traceUnobserved || right === __traceUnobserved) return;
            coverage.comparable = true;
            if (__same(left, right)) return;
            changedCount++;
            if (diff.length >= limit) return;
            const safePath = __tracePath(path);
            const secret = __test(__traceSecretKey, path) || safePath === "[redacted]";
            __arrayPush(diff, {
                path: safePath,
                op: left === absent ? "add" : right === absent ? "remove" : "replace",
                before: summarize(left, secret),
                after: summarize(right, secret)
            });
        };
        // Snapshot values are primitives or internal arrays of primitive slots.
        if (__isArray(before) && __isArray(after)) {
            coverage.comparable = true;
            if (before.length !== after.length) {
                const longer = before.length > after.length ? before : after;
                if (!__traceDescriptor(longer, longer.length - 1)) compare(before.length, after.length, root + ".length");
            }
            const beforeKeys = __keys(before);
            const keys = __concat(beforeKeys, __arrayFilter(__keys(after), key => !__traceHasOwn(before, key)));
            for (let i = 0; i < keys.length; i++) {
                const key = keys[i];
                const a = __traceDescriptor(before, key);
                const b = __traceDescriptor(after, key);
                if ((!a && __traceWeakSetHas(__traceIncompleteObjects, before)) || (!b && __traceWeakSetHas(__traceIncompleteObjects, after))) continue;
                compare(a ? a.value : absent, b ? b.value : absent, root + "[" + key + "]");
            }
        } else compare(before, after, root);
        return { diff, diff_truncated: changedCount > diff.length, changed_count: changedCount };
    };
    const __traceObserverFrame = /(?:^|\.)(?:__qa\w*|__trace\w*|__zt\w*|__run|record|recordDiff|recordLongTimer|traceMutation)$/;
    const __traceWrapperFrame = /^(?:bound\s+|(?:Proxy|Reflect|Object|Function(?:\.prototype)?)\.(?:apply|construct)$|(?:apply|construct|(?:scriptlet|adapter)(?:Wrapper|Trampoline))$)/;
    const __traceFunctionLabel = /^[a-zA-Z_$][\w$]*(?:\.[a-zA-Z_$][\w$]*)*$/;
    const __tracePageOrigin = location.origin;
    const __traceDecode = decodeURIComponent;
    const __traceFrameLocation = location => {
        let origin = null, path = null, script_origin_kind = "unknown";
        if (__test(/^(?:blob|data|zeus):/i, location)) {
            script_origin_kind = "extension_or_internal";
        } else if (__test(/^(?:eval\b|<anonymous>$|VM\d*\b|about:blank(?:[?#]|$)|evalmachine\.<anonymous>$|$)/i, location)) {
            script_origin_kind = "injected_or_eval";
        } else if (__test(/^zeus-scriptlet:\/\//i, location)) {
            const match = __exec(/^zeus-scriptlet:\/\/([a-z0-9._@-]{1,128})(?:\/([^?#\s]{1,128}))?/i, location);
            if (match) {
                script_origin_kind = "zeus_scriptlet";
                origin = "zeus-scriptlet://" + match[1];
                path = match[2] ? "/" + match[2] : "/";
            }
        } else if (__test(/^(?:https?|chrome-extension|edge-extension):\/\//i, location)) {
            try {
                const url = new __traceUrlConstructor(location);
                const protocol = __traceApply(__traceUrlProtocol, url, []);
                const host = __traceApply(__traceUrlHost, url, []);
                if (host && host.length <= 253 && __test(/^[a-z0-9.\-:\[\]]+$/i, host)) {
                    const web = protocol === "http:" || protocol === "https:";
                    const candidate = protocol + "//" + host;
                    script_origin_kind = web ? (candidate === __tracePageOrigin ? "same_origin_page" : "third_party_script")
                        : "extension_or_internal";
                    origin = candidate;
                    const pathname = __traceApply(__traceUrlPathname, url, []);
                    if (pathname && !__startsWith(pathname, "//")) {
                        const safe = __traceUrlPath(pathname);
                        const decoded = __traceDecode(safe);
                        path = __test(/[@\\\x00-\x1f\x7f]/, decoded) || __traceText(decoded) === "[redacted]"
                            ? "/[redacted]" : __replace(__slice(safe, 0, 128), /%(?:[0-9a-f])?$/i, "");
                    }
                }
            } catch {}
        }
        return { origin, path, script_origin_kind };
    };
    const __stackPrototype = __stackError.prototype;
    const __stackGetPrototype = __getPrototype;
    const __stackOwners = [__stackError, __stackFunctionPrototype, __stackObjectPrototype];
    const __stackProperties = ["stack", "name", "message"];
    const __stackOriginal = __arrayMap(__stackProperties, key => __traceDescriptor(__stackPrototype, key));
    const __stackDescriptorMatches = (current, original) => current === original ||
        (!!current && !!original && __arrayEvery(["get", "set", "value"], key =>
            __traceHasOwn(current, key) ? __traceHasOwn(original, key) && current[key] === original[key]
                : !__traceHasOwn(original, key)));
    const __stackSafe = () => {
        if (__stackGetPrototype(__stackError) !== __stackFunctionPrototype
            || __stackGetPrototype(__stackFunctionPrototype) !== __stackObjectPrototype
            || __stackGetPrototype(__stackPrototype) !== __stackObjectPrototype) return false;
        for (let i = 0; i < __stackOwners.length; i++) {
            const owner = __stackOwners[i];
            if (__traceDescriptor(owner, "prepareStackTrace")) return false;
            const limit = __traceDescriptor(owner, "stackTraceLimit");
            if (limit && (!__traceHasOwn(limit, "value") || typeof limit.value !== "number")) return false;
        }
        return __arrayEvery(__stackProperties, (key, index) =>
            __stackDescriptorMatches(__traceDescriptor(__stackPrototype, key), __stackOriginal[index]));
    };
    let __stackGet;
    try {
        if (__stackSafe()) {
            // Newer V8 exposes an own native stack getter on each Error.
            const descriptor = __traceDescriptor(new __stackError(), "stack");
            if (descriptor && __traceHasOwn(descriptor, "get")) __stackGet = descriptor.get;
            else if (__stackOriginal[0] && __traceHasOwn(__stackOriginal[0], "get")) __stackGet = __stackOriginal[0].get;
        }
    } catch {}
    const __traceCaller = () => {
        let filtered = false;
        try {
            if (__stackGet && __stackSafe()) {
                const stack = __traceApply(__stackGet, new __stackError(), []);
                const caller_stack = [];
                let primary_caller = null;
                const frames = typeof stack === "string" ? __split(__slice(stack, 0, 8192), "\n") : [];
                for (let i = 1; i < __min(frames.length, 65); i++) {
                    const frame = frames[i];
                    const body = __exec(/^\s*at\s+(.*)$/, frame)?.[1];
                    if (!body) continue;
                    const named = __exec(/^([^()]+?) \((.*)\)$/, body);
                    const name = __replace(__replace((named?.[1] ?? "<anonymous>"), /^(?:async |new )+/, ""), / \[as [\w$]+\]$/, "");
                    if (__test(__traceObserverFrame, name)) {
                        filtered = true;
                        if (__test(/(?:^|\.)__qa(?:Program|Dispatch)$/, name)) break;
                        continue;
                    }
                    const wrapper = __test(__traceWrapperFrame, name);
                    const source = named?.[2] ?? __replace(body, /^async /, "");
                    const coords = __exec(/^(.*):(\d{1,9}):(\d{1,9})$/, source);
                    if ((!coords && !(wrapper && (source === "native" || source === "<anonymous>")))
                        || __startsWith(source, "node:")) continue;
                    const label = __replace(name, /^bound\s+/, "");
                    const fn_name = label.length <= 80 && __test(__traceFunctionLabel, label) && __traceText(label) !== "[redacted]"
                        ? label : "<anonymous>";
                    const details = { fn_name, ...__traceFrameLocation(coords?.[1] ?? ""), line: +(coords?.[2] ?? 0), col: +(coords?.[3] ?? 0) };
                    __arrayPush(caller_stack, __traceFreeze({ ...details, role: wrapper ? "wrapper" : "subject" }));
                    if (!wrapper && primary_caller === null) primary_caller = __traceFreeze(details);
                    if (caller_stack.length === 8) break;
                }
                if (caller_stack.length) {
                    const { fn_name, line, col } = primary_caller ?? caller_stack[0];
                    return { caller: fn_name + ":" + line + ":" + col, caller_source: "page_or_scriptlet",
                        caller_stack: __traceFreeze(caller_stack), primary_caller };
                }
            }
        } catch {}
        return { caller: null, caller_source: filtered ? "observer_filtered_out" : "unknown", caller_stack: null, primary_caller: null };
    };
    // Bound supplemental attribution at export without displacing base evidence rows.
    const __traceLoss = (dropped_events_count, init_events_preserved) => ({
        dropped_events_count, init_events_preserved, truncated_fields_count: 0, omitted_fields: []
    });
    const __traceOmit = (loss, field) => {
        if (!__arrayIncludes(loss.omitted_fields, field)) {
            __arrayPush(loss.omitted_fields, field);
            __arraySort(loss.omitted_fields);
        }
    };
    const __traceStackPool = (() => {
        const stackByKey = new __Map();
        const stackById = new __Map();
        const charCodeAt = __uncurry(String.prototype.charCodeAt);
        const bigint = BigInt;
        const asUintN = BigInt.asUintN;
        const hex = __uncurry(BigInt.prototype.toString);
        const zeros = "0000000000000000";
        const intern = (frames, key) => {
            const existing = __traceMapGet(stackByKey, key);
            if (existing !== undefined) return existing;
            // FNV-1a over the serialized UTF-16 code units.
            let hash = 0xcbf29ce484222325n;
            for (let i = 0; i < key.length; i++) {
                hash = asUintN(64, (hash ^ bigint(charCodeAt(key, i))) * 0x100000001b3n);
            }
            let stack_hash;
            do {
                stack_hash = "stk_" + __slice(zeros + hex(hash, 16), -16);
                hash = asUintN(64, hash + 1n);
            } while (__traceMapHas(stackById, stack_hash));
            __traceMapSet(stackByKey, key, stack_hash);
            __traceMapSet(stackById, stack_hash, __traceFreeze({
                stack_hash, frames: __traceFreeze(__arraySlice(frames)), frame_count: frames.length
            }));
            return stack_hash;
        };
        const count = () => __mapSize(stackById);
        const snapshot = () => {
            const stacks = [];
            __mapForEach(stackById, entry => __arrayPush(stacks, entry));
            return __traceFreeze({ stacks: __traceFreeze(stacks), total_unique_stacks: count() });
        };
        const forRows = rows => {
            const seen = new __Map();
            const stacks = [];
            for (let i = 0; i < rows.length; i++) {
                const id = rows[i].caller_stack_hash;
                const entry = __traceMapGet(stackById, id);
                if (!entry || __traceMapHas(seen, id)) continue;
                __traceMapSet(seen, id, true);
                __arrayPush(stacks, entry);
            }
            return stacks;
        };
        return __traceFreeze({ intern, snapshot, count, forRows });
    })();
    if (!__traceHasOwn(window, "__zeusQaCallerStacks")) {
        __traceDefine(window, "__zeusQaCallerStacks", {
            value: __traceFreeze({ snapshot: __traceStackPool.snapshot, count: __traceStackPool.count })
        });
    }
    const __traceInternStack = (frames, key = __stringify(frames)) => __traceStackPool.intern(frames, key);
    const __traceBudgetCallers = (rows, remaining) => {
        for (let i = rows.length - 1; i >= 0; i--) {
            const row = rows[i];
            if (!row.caller_stack?.length) continue;
            const key = __stringify(row.caller_stack);
            const caller_stack_hash = __traceInternStack(row.caller_stack, key);
            const bytes = key.length + 16;
            const fits = bytes <= remaining;
            if (fits) remaining -= bytes;
            rows[i] = __traceFreeze({ ...row, caller_stack_hash, caller_stack: fits ? row.caller_stack : null });
        }
        return rows;
    };
    let traceAsyncOperation = () => null;
    if (!window.__zeusQaScriptletTrace) {
        // Collect document-start owners once, before a scriptlet or page can
        // replace the global constructors with accessors or proxies.
        const hookOwners = __traceMeasure("wrapper", () => {
            const owners = [[JSON, "parse", "JSON.parse"], [JSON, "stringify", "JSON.stringify"]];
            for (const [name, keys] of [["Response", ["json", "text"]], ["XMLHttpRequest", ["open", "send"]]]) {
                const constructor = __traceDescriptor(window, name)?.value;
                const prototype = constructor && __traceDescriptor(constructor, "prototype")?.value;
                if (prototype) for (const key of keys) __arrayPush(owners, [prototype, key, name + ".prototype." + key]);
            }
            return owners;
        });
        const phases = new __Set(["registered", "invoked", "injected", "started", "applied", "skipped", "error", "mutation", "state_change",
            "hook_installed", "handler_executed"]);
        const statuses = new __Set(["registered", "not_executed", "applied", "no_change", "partial", "failed", "skipped", "unknown", "installed"]);
        const scopes = new __Set(["argument", "target_object", "return_value", "async_return_value", "multiple", "unobservable"]);
        const callerSources = new __Set(["page_or_scriptlet", "observer_filtered_out", "unknown"]);
        const routineStatuses = new __Set(["no_change", "not_executed", "skipped", "partial", "unknown"]);
        const bucket = (cap, byteLimit) => ({ rows: new __Map(), cap, byteLimit, bytes: 0 });
        // Separate byte limits keep large diffs from taking space from another protected tier.
        const init = bucket(32, 24 * 1024);
        const change = bucket(48, 40 * 1024);
        const error = bucket(32, 24 * 1024);
        const routine = bucket(64, 64 * 1024);
        const tail = bucket(120, 64 * 1024);
        const encoder = new TextEncoder();
        const encode = encoder.encode.bind(encoder);
        let dropped = 0, droppedRows = 0, droppedRange = null, order = 0;
        const evict = tier => {
            const key = __mapNext(__mapKeys(tier.rows)).value;
            const item = __traceMapGet(tier.rows, key);
            __traceMapDelete(tier.rows, key);
            tier.bytes -= item.bytes;
            dropped += item.repeat_count ?? 1;
            droppedRows++;
            droppedRange = includeDroppedEpoch(droppedRange, item.first_epoch_ms ?? item.row.epoch_ms);
            droppedRange = includeDroppedEpoch(droppedRange, item.last_epoch_ms ?? item.row.epoch_ms);
        };
        const enforceBudget = tier => {
            while (tier.bytes > tier.byteLimit) evict(tier);
            while (routine.bytes + tail.bytes + 2 > 64 * 1024) evict(__mapSize(tail.rows) ? tail : routine);
        };
        const retain = (tier, key, row) => {
            const { caller_stack, primary_caller, ...base } = row;
            const bytes = encode(__stringify(base)).length + 1;
            if (tier === init && (__mapSize(init.rows) === init.cap || init.bytes + bytes > init.byteLimit)) tier = tail;
            if (__mapSize(tier.rows) === tier.cap) evict(tier);
            const { repeat_count, first_epoch_ms, last_epoch_ms } = row;
            __traceMapSet(tier.rows, key, { row: __traceFreeze(row), bytes, repeat_count, first_epoch_ms, last_epoch_ms });
            tier.bytes += bytes;
            enforceBudget(tier);
        };
        const byOccurrence = (a, b) => a.epoch_ms - b.epoch_ms || a.execution_order - b.execution_order;
        const exportTiers = (tiers, callerBytes) => __traceBudgetCallers(
            __arraySort(__arrayMap(__arrayFlatMap(tiers, tier => __mapRows(tier.rows, item => item)), ({ row, repeat_count, first_epoch_ms, last_epoch_ms }) => repeat_count > 1
                    ? __traceFreeze({ ...row, repeat_count, first_epoch_ms, last_epoch_ms }) : row), byOccurrence), callerBytes);
        const events = loss => __arraySort(__concat(
            exportTiers([init], 8 * 1024), exportTiers([change], 16 * 1024),
            exportTiers([error], 8 * 1024), exportTiers([routine, tail], 16 * 1024)
        ), byOccurrence);
        const integer = (value, min = 0) => __safeInteger(value) && value >= min ? value : null;
        const boolean = value => typeof value === "boolean" ? value : null;
        __traceDefine(window, "__zeusQaScriptletTrace", {
            value: __traceFreeze({
                diffValues,
                snapshotArguments: (...args) => __traceSnapshot(args, true),
                measure: __traceMeasure,
                delegate: __traceDelegate,
                now: () => __round(__origin + __elapsed()),
                compareSnapshots: __traceCompare,
                hookIntrinsics: __traceFreeze({
                    descriptor: __traceDescriptor, hasOwn: __traceHasOwn, same: __same,
                    map: __arrayMap, push: __arrayPush, concat: __concat, includes: __arrayIncludes,
                    every: __arrayEvery, some: __arraySome, max: __max
                }),
                hookTargets: () => __arrayMap(hookOwners, row => __arraySlice(row)),
                recordDiff(scriptlet, target, op, beforeVal, afterVal, meta) {
                    let outcome;
                    try { outcome = diffValues(beforeVal, afterVal); }
                    catch { outcome = { status: "failed" }; }
                    this.record({
                        scriptlet, target, op, phase: "mutation", ...outcome,
                        request_url_hint: meta?.request_url_hint, request_method: meta?.request_method,
                        request_id: meta?.request_id, reason: meta?.reason, rule_version: meta?.rule_version
                    });
                },
                record(entry, ruleVersion) {
                    __traceMeasure("record", function __traceRecordCall() { __traceRecord(entry, __elapsed(), ruleVersion); });
                },
                get overhead() {
                    const { record, diff, wrapper, snapshot } = costs;
                    return {
                        record_calls: record.calls, diff_calls: diff.calls, wrapper_calls: wrapper.calls,
                        snapshot_calls: snapshot.calls, aggregated_hits: aggregatedHits,
                        total_ms: record.ms + diff.ms + wrapper.ms + snapshot.ms, max_call_ms: maxCallMs,
                        record_ms: record.ms, diff_ms: diff.ms, wrapper_ms: wrapper.ms, snapshot_ms: snapshot.ms
                    };
                },
                get dropped() { return dropped; },
                get droppedRange() { return droppedRange && { ...droppedRange }; },
                get events() { return this.summary.events; },
                get summary() {
                    const loss = __traceLoss(droppedRows, __mapSize(init.rows));
                    return { events: events(loss), dropped, dropped_range: this.droppedRange, ...loss };
                }
            })
        });
        function __tracePreviews(entry, target) {
            const secretTarget = target === "[redacted]" ||
                (typeof entry.target === "string" && __test(__traceSecretKey, entry.target));
            const preview = value => secretTarget && typeof value === "string" ? "[redacted]" : __traceText(value);
            return { secretTarget, before_preview: preview(entry.before_preview), after_preview: preview(entry.after_preview) };
        }
        function __traceRecord(entry, elapsed, ruleVersion) {
            if (!entry || typeof entry !== "object") return;
            if (!__traceSetHas(phases, entry.phase)) return;
            const target = __traceText(entry.target, 96);
            const scriptlet = __traceText(entry.scriptlet, 64) ?? "unknown";
            const op = __traceText(entry.op, 32);
            const request_url_hint = __traceUrl(entry.request_url_hint);
            const observation_scope = __traceSetHas(scopes, entry.observation_scope) ? entry.observation_scope : null;
            const observability_reason = __traceText(entry.observability_reason);
            const changed_count = integer(entry.changed_count);
            let status = __traceSetHas(statuses, entry.status) ? entry.status
                : entry.phase === "error" ? "failed"
                : entry.phase === "skipped" ? "skipped"
                : entry.phase === "registered" ? "registered"
                : entry.phase === "hook_installed" ? "installed"
                : (entry.phase === "invoked" || entry.phase === "handler_executed") && changed_count > 0 ? "applied"
                : null;
            let previews;
            if (status === null && __arrayIncludes(["applied", "mutation", "state_change"], entry.phase)) {
                previews = __tracePreviews(entry, target);
                const { before_preview, after_preview } = previews;
                const comparable = before_preview !== null && after_preview !== null &&
                    before_preview !== "[redacted]" && after_preview !== "[redacted]";
                status = entry.phase === "applied" ? comparable ? "applied" : null
                    : comparable ? (entry.before_preview === entry.after_preview ? "no_change" : "applied") : "unknown";
            }
            const epoch = integer(entry.epoch_ms);
            const epoch_ms = epoch ?? __round(__origin + elapsed);
            const execution_order = ++order;
            let protectedTier = null;
            if (status !== "partial" && status !== "unknown") {
                if (entry.phase === "error" || status === "failed") protectedTier = error;
                else if (entry.phase === "registered" || entry.phase === "hook_installed" || entry.phase === "started") protectedTier = init;
                else if (entry.phase === "mutation" || ((entry.phase === "handler_executed" || entry.phase === "invoked") &&
                    (status === "applied" || changed_count > 0))) protectedTier = change;
            }
            const asyncLink = traceAsyncOperation("scriptlet", entry.phase);
            const routineKey = !protectedTier && __traceSetHas(routineStatuses, status)
                ? __stringify([scriptlet, entry.phase, target, op, status, observation_scope, observability_reason, request_url_hint])
                : null;
            const previous = __traceMapGet(routine.rows, routineKey);
            if (previous) {
                const first = __min(previous.first_epoch_ms, epoch_ms);
                const last = __max(previous.last_epoch_ms, epoch_ms);
                const count = previous.repeat_count + 1;
                // These three integers are the only serialized fields that change.
                const bytes = __String(first).length + __String(last).length + __String(count).length
                    - __String(previous.first_epoch_ms).length - __String(previous.last_epoch_ms).length
                    - __String(previous.repeat_count).length;
                previous.first_epoch_ms = first;
                previous.last_epoch_ms = last;
                previous.repeat_count = count;
                previous.bytes += bytes;
                routine.bytes += bytes;
                __traceMapDelete(routine.rows, routineKey);
                __traceMapSet(routine.rows, routineKey, previous);
                aggregatedHits++;
                enforceBudget(routine);
                return;
            }
            const { secretTarget, before_preview, after_preview } = previews ?? __tracePreviews(entry, target);
            const observation_certainty = status === "partial" || status === "unknown" ? status
                : status === null ? "unknown" : "observed";
            const diff = __isArray(entry.diff) ? __traceFreeze(__arrayFlatMap(__arraySlice(entry.diff, 0, 24), item => {
                if (typeof item?.path !== "string" || !item.path || !__arrayIncludes(["add", "remove", "replace"], item.op)) return [];
                const path = __tracePath(item.path);
                const secret = secretTarget || __test(__traceSecretKey, item.path) || path === "[redacted]";
                const before = item.op === "add" ? null : __traceSummary(item.before, secret);
                const after = item.op === "remove" ? null : __traceSummary(item.after, secret);
                if ((item.op !== "add" && !before) || (item.op !== "remove" && !after)) return [];
                return [__traceFreeze({ path, op: item.op, before, after })];
            })) : null;
            const suppliedObserver = typeof entry.caller === "string" &&
                __test(__traceObserverFrame, __replace(entry.caller, /:\d+:\d+$/, ""));
            const caller = __traceText(entry.caller);
            const attribution = suppliedObserver ? { caller: null, caller_source: "observer_filtered_out" }
                : __traceSetHas(callerSources, entry.caller_source)
                ? { caller: entry.caller_source === "page_or_scriptlet" ? caller : null, caller_source: entry.caller_source }
                : caller ? { caller, caller_source: "unknown" } : __traceCaller();
            const row = {
                ...asyncLink,
                epoch_ms,
                t_ms: epoch === null ? __round(elapsed) : integer(__round(epoch - __origin)),
                scriptlet,
                phase: entry.phase,
                execution_order,
                context_kind: contextKind,
                rule_version: integer(ruleVersion ?? entry.rule_version, 1),
                started_epoch_ms: integer(entry.started_epoch_ms),
                finished_epoch_ms: integer(entry.finished_epoch_ms),
                duration_ms: integer(entry.duration_ms),
                target,
                op,
                fields: __isArray(entry.fields) ? __traceFreeze(__arrayMap(__arrayFilter(__arraySlice(entry.fields, 0, 12), f => typeof f === "string"), f => __traceText(f, 48))) : null,
                reason: __traceText(entry.reason),
                before_preview,
                after_preview,
                status, diff,
                observation_certainty,
                observation_scope,
                observability_reason,
                arg_changed: boolean(entry.arg_changed),
                target_changed: boolean(entry.target_changed),
                return_changed: boolean(entry.return_changed),
                diff_truncated: entry.diff_truncated === true || (diff !== null && entry.diff.length > diff.length),
                changed_count,
                request_url_hint,
                request_method: __traceMethod(entry.request_method),
                request_id: __traceId(entry.request_id),
                ...attribution
            };
            if (protectedTier) retain(protectedTier, execution_order, row);
            else if (routineKey === null) retain(tail, execution_order, row);
            else retain(routine, routineKey, { ...row, repeat_count: 1,
                first_epoch_ms: epoch_ms, last_epoch_ms: epoch_ms });
        }
    }

    if (contextKind !== "top_frame") return;
    const apply = __traceApply;
    const eventTarget = __getter(window.Event?.prototype, "target");
    const targetOf = event => __readGetter(eventTarget, event, "target");
    const wrap = (target, op, observe, failed) => {
        try {
            const original = target?.[op];
            if (typeof original !== "function") return;
            target[op] = new __Proxy(original, {
                apply: function __traceObserveApply(native, receiver, args) {
                    let result;
                    try {
                        result = apply(native, receiver, args);
                    } catch (error) {
                        try { failed?.(receiver, error); } catch {}
                        throw error;
                    }
                    try { observe(receiver, args, result); } catch {}
                    return result;
                }
            });
        } catch {}
    };

    const pageSessionId = "pg_" + __round(__origin) + "_" + __slice(__numberString(__random(), 36), 2);
    const navTransitions = [];
    let navSeq = 0;
    let lastTransition = null;
    let lastSpaPlayback = null;
    let checkUrl = () => {};
    if (!window.__zeusQaVisibility) {
        const changes = [];
        __traceDefine(window, "__zeusQaVisibility", {
            value: __traceFreeze({ initial_visibility: document.visibilityState, changes })
        });
        document.addEventListener("visibilitychange", () => {
            if (changes.length < 32) {
                __arrayPush(changes, {
                    state: document.visibilityState,
                    t_ms: Math.round(performance.now()),
                    epoch_ms: Date.now()
                });
            }
        });
    }
    if (!window.__zeusQaNavTransitions) {
        const pageHistory = history;
        const path = () => location.origin + location.pathname;
        let previousHref = location.href;
        let previousPath = path();
        let previousQuery = location.search;
        const recordTransition = trigger => {
            const href = location.href;
            const t = __elapsed();
            const sameHref = href === previousHref;
            if (sameHref && (trigger === "url_change" || (lastTransition && t - lastTransition.t_ms < 50))) return;
            const toPath = path();
            const query = location.search;
            lastTransition = {
                seq: ++navSeq, navigation_kind: "spa_transition", trigger,
                from_path: __slice(previousPath, 0, 512), to_path: __slice(toPath, 0, 512),
                query_changed: previousPath === toPath && previousQuery !== query,
                epoch_ms: __round(__origin + t), t_ms: t,
                pre_transition_session_id: lastSpaPlayback?.session?.id ?? null,
                awaiting_new_session: true,
                first_playing_session_id: null,
                first_playing_since_transition_ms: null
            };
            previousHref = href;
            previousPath = toPath;
            previousQuery = query;
            if (navTransitions.length === 60) __arrayShift(navTransitions);
            __arrayPush(navTransitions, lastTransition);
        };
        checkUrl = () => { try { recordTransition("url_change"); } catch {} };
        __traceDefine(window, "__zeusQaNavTransitions", {
            value: __traceFreeze({
                page_session_id: pageSessionId,
                get spa_nav_seq() { checkUrl(); return navSeq; },
                get pre_transition_session_id() { checkUrl(); return lastTransition?.pre_transition_session_id ?? null; },
                get awaiting_new_session() { checkUrl(); return lastTransition?.awaiting_new_session ?? false; },
                get events() { checkUrl(); return __arrayMap(navTransitions, event => ({ ...event, t_ms: __round(event.t_ms) })); }
            })
        });
        for (const method of ["pushState", "replaceState"]) {
            try {
                pageHistory[method] = new __Proxy(pageHistory[method], {
                    apply: function __traceHistoryApply(native, receiver, args) {
                        const result = apply(native, receiver, args);
                        try { if (receiver === pageHistory) recordTransition(method); } catch {}
                        return result;
                    }
                });
            } catch {}
        }
        for (const type of ["popstate", "hashchange"]) {
            window.addEventListener(type, event => {
                try { if (event.isTrusted) recordTransition(type); } catch {}
            }, { passive:true });
        }
        try {
            window.navigation?.addEventListener("currententrychange", event => {
                try { if (event.isTrusted) recordTransition("navigation_api"); } catch {}
            });
        } catch {}
        // Catch changes made without a History wrapper or navigation event.
        try { window.setInterval(checkUrl, 250); } catch {}
    }

    if (!window.__zeusQaRuntimeDiag) {
        const nativeInterval = window.setInterval;
        const nativeRaf = window.requestAnimationFrame;
        const nativeCancelRaf = window.cancelAnimationFrame;
        const nativeMicrotask = window.queueMicrotask;
        const NativeChannel = window.MessageChannel;
        const channelPort1 = __getter(NativeChannel?.prototype, "port1");
        const channelPort2 = __getter(NativeChannel?.prototype, "port2");
        const portPrototype = window.MessagePort?.prototype;
        const nativePost = portPrototype?.postMessage;
        const onmessage = portPrototype && __traceDescriptor(portPrototype, "onmessage");
        const reflectGet = Reflect.get;
        const construct = Reflect.construct;
        const targetPrototype = EventTarget.prototype;
        const listen = targetPrototype.addEventListener;
        const unlisten = targetPrototype.removeEventListener;
        const aborted = __getter(window.AbortSignal?.prototype, "aborted");
        // Chromium exposes isTrusted as an unforgeable own accessor.
        const trusted = (() => {
            try { return __getter(new window.Event(""), "isTrusted"); } catch {}
        })();
        const outgoing = new __WeakMap();
        const incoming = new __WeakMap();
        const deliveries = new __WeakMap();
        const rafs = new __Map();
        const ASYNC_CAP = 32768;
        const ASYNC_DRAIN_BYTES = 1024 * 1024;
        const ASYNC_ANCHOR_CAP = 2048;
        const asyncEncoder = new TextEncoder();
        const encodeAsync = asyncEncoder.encode.bind(asyncEncoder);
        const RAF_CAP = 256;
        const dispatch = targetPrototype.dispatchEvent;
        const eventType = __getter(window.Event?.prototype, "type");
        const dispatches = new __WeakMap();
        let capture, currentEvent, currentAsyncId, currentRow, sequence = 0;
        let asyncInstalled = false, intervalInstalled = false, listenersInstalled = false;
        const activeCapture = () => capture && __elapsed() <= capture.until ? capture : null;
        const eventId = () => pageSessionId + ":" + ++sequence;
        const note = (reason, session = activeCapture()) => {
            if (session) __traceWeakSetAdd(session.reasons, reason);
        };
        const gaps = {
            promise:{ name:"native_promise_then_unpatched_use_cdp_async_stack" },
            late:{ name:"callbacks_registered_before_capture_unobserved" },
            listeners:{ name:"event_listeners_require_document_start" },
            timerArguments:{ name:"native_timer_argument_coercion_unobserved" },
            delivery:{ name:"message_port_peer_or_delivery_unobserved" },
            api:{ name:"async_api_unavailable_or_replaced" },
            abort:{ name:"abort_signal_listener_removal_unobserved" },
            crossRealm:{ name:"message_port_cross_realm_or_unwrapped_sends_unobserved" }
        };
        const reasons = __arrayMap(__keys(gaps), key => gaps[key]);
        const retainAsync = (session, fields) => {
            const event_id = eventId();
            const t_ms = __round(__elapsed());
            const epoch_ms = __round(__origin + t_ms);
            const index = session.total++ % ASYNC_CAP;
            if (session.rows[index]) {
                session.drained++;
                session.snapshotDropped++;
                const lostEpoch = session.rows[index].epoch_ms;
                session.droppedRange = includeDroppedEpoch(session.droppedRange, lostEpoch);
                const lostIndex = session.total - 1 - ASYNC_CAP;
                if (!__traceMapHas(session.long_lived_registrations, lostIndex) &&
                    lostIndex >= (session.nativeReply?.next_index ?? session.nativeAck)) {
                    session.nativeDropRange = includeDroppedEpoch(session.nativeDropRange, lostEpoch);
                }
            }
            session.rows[index] = { ...fields, event_id, epoch_ms, t_ms, causal_certainty:"direct" };
            return event_id;
        };
        traceAsyncOperation = (kind, op, metadata) => {
            const session = activeCapture();
            if (!session?.enabled || !currentEvent) return null;
            const link = { parent_event_id:currentEvent, async_context_id:currentAsyncId, causal_certainty:"direct" };
            retainAsync(session, { ...link, async_kind:kind, phase:"invoked", op, ...metadata });
            return link;
        };
        const emit = (entry, phase, parent, origin) => {
            const session = activeCapture();
            if (!entry || entry.captureId !== session?.id) return null;
            const execution = phase === "executed";
            const listener = entry.kind === "event_listener" && execution;
            return retainAsync(session, {
                parent_event_id:parent ?? null, async_id:entry.id, async_kind:entry.kind,
                phase, delay_ms:entry.delay,
                caller_stack:phase === "registered" ? entry.stack : null,
                ...(execution ? {
                    registration_event_id:entry.registered,
                    registration_parent_event_id:entry.parent ?? null,
                    registration_caller:entry.caller
                } : null),
                ...(listener ? {
                    dispatch_event_id:origin?.id ?? null,
                    dispatch_parent_event_id:origin?.parent ?? null,
                    dispatch_caller:origin?.caller ?? null
                } : null)
            });
        };
        const register = function __traceRegister(kind, delay = null, caller = null, longLived = false) {
            const session = activeCapture();
            if (!session?.enabled) return null;
            const attribution = caller ?? __traceCaller();
            const entry = { __proto__:null, captureId:session.id, id:eventId(), kind, delay,
                parent:currentEvent, stack:attribution.caller_stack && __arraySlice(attribution.caller_stack, 0, 1), caller:attribution.primary_caller };
            entry.registered = emit(entry, "registered", currentEvent);
            if (longLived) {
                const anchors = session.long_lived_registrations;
                const parent = currentRow?.session === session ? currentRow : null;
                const needed = parent && !__traceMapHas(anchors, parent.index) ? 2 : 1;
                if (__mapSize(anchors) + needed <= ASYNC_ANCHOR_CAP) {
                    if (parent) __traceMapSet(anchors, parent.index, parent.row);
                    const index = session.total - 1;
                    __traceMapSet(anchors, index, session.rows[index % ASYNC_CAP]);
                }
            }
            return entry;
        };
        const cancel = entry => emit(entry, "cancelled", entry?.registered);
        const invoke = (entry, callback, receiver, args, origin) => {
            let execution;
            try {
                const scheduledBy = entry?.kind !== "event_listener" ? entry?.parent : null;
                execution = emit(entry, "executed", origin?.id ?? scheduledBy ?? entry?.registered, origin);
            } catch {}
            if (!execution) return apply(callback, receiver, args);
            const previous = currentEvent, previousAsync = currentAsyncId, previousRow = currentRow;
            const index = capture.total - 1;
            currentRow = { session:capture, index, row:capture.rows[index % ASYNC_CAP] };
            currentEvent = execution;
            currentAsyncId = entry.id;
            let phase = "completed";
            try {
                return apply(callback, receiver, args);
            } catch (error) {
                phase = "threw";
                throw error;
            } finally {
                currentEvent = previous;
                currentAsyncId = previousAsync;
                currentRow = previousRow;
                try { emit(entry, phase, execution); } catch {}
            }
        };
        const loseDelivery = queue => {
            if (!queue) return;
            queue.lost = true;
            queue.pending = null;
            note(gaps.delivery);
        };
        const messageEntry = (receiver, event) => {
            const queue = __traceWeakGet(incoming, receiver);
            if (!queue || !trusted || !apply(trusted, event, [])) return null;
            if (__traceWeakHas(deliveries, event)) return __traceWeakGet(deliveries, event);
            const entry = queue.pending;
            queue.pending = null;
            __traceWeakSet(deliveries, event, entry);
            if (!entry) note(gaps.delivery);
            return entry;
        };
        // Keep native dispatch, options conversion, and callback identity in charge.
        const installListeners = () => {
            const owners = new __WeakMap();
            const proto = targetPrototype;
            if (proto.addEventListener !== listen || proto.removeEventListener !== unlisten) return false;
            const listenerProxy = (native, adding) => new __Proxy(native, {
                apply: function __traceListenerApply(fn, owner, args) {
                    const listener = args[1];
                    if (!__traceReference(listener) || !__traceReference(owner)) return apply(fn, owner, args);
                    // Check the native receiver before performing observable Web IDL conversions.
                    apply(unlisten, owner, ["", null]);
                    const type = `${args[0]}`;
                    const options = args[2];
                    const dictionary = __traceReference(options);
                    const capture = dictionary ? !!reflectGet(options, "capture") : !!options;
                    let once = false, signal;
                    if (dictionary) {
                        args[2] = new __Proxy({ __proto__:null }, {
                            get(_, key) {
                                if (key === "capture") return capture;
                                const value = reflectGet(options, key);
                                if (key === "once") once = !!value;
                                if (key === "signal") signal = value;
                                return value;
                            }
                        });
                    }
                    args[0] = type;
                    let types = __traceWeakGet(owners, owner);
                    if (!types && adding) __traceWeakSet(owners, owner, types = new __WeakMap());
                    let keys = types && __traceWeakGet(types, listener);
                    if (!keys && adding) __traceWeakSet(types, listener, keys = new __Map());
                    const key = (capture ? "1" : "0") + type;
                    const queue = type === "message" ? __traceWeakGet(incoming, owner) : null;
                    let slot = keys && __traceMapGet(keys, key);
                    if (!slot && adding) {
                        slot = { __proto__:null, pending:0, added:false, wrapper:function __traceEventListener(event) {
                            const deliver = queue && messageEntry(this, event);
                            if (slot.once && __traceMapGet(keys, key) === slot) {
                                slot.added = false;
                                if (slot.pending === 0) __traceMapDelete(keys, key);
                                if (queue && --queue.listeners === 0 && !queue.handler) loseDelivery(queue);
                            }
                            const call = typeof listener === "function" ? listener : function __traceHandleEvent(...args) {
                                return apply(listener.handleEvent, listener, args);
                            };
                            return deliver ? invoke(slot.entry ?? deliver, call, this, arguments,
                                { id:deliver.registered, parent:deliver.parent, caller:deliver.caller })
                                : invoke(slot.entry, call, this, arguments, __traceWeakGet(dispatches, event));
                        }};
                        // A getter for once/passive/signal may reenter add/remove.
                        // Native deduplication must see the same callback during that call.
                        __traceMapSet(keys, key, slot);
                    }
                    if (!slot) return apply(fn, owner, args);
                    args[1] = slot.wrapper;
                    slot.pending++;
                    try {
                        const result = apply(fn, owner, args);
                        try {
                            if (!adding && slot.added) {
                                if (queue && --queue.listeners === 0 && !queue.handler) loseDelivery(queue);
                                slot.added = false;
                                cancel(slot.entry);
                            }
                            if (adding && !(signal && aborted && apply(aborted, signal, []))) {
                                const duplicate = slot.added && (!slot.signal || !aborted ||
                                    !apply(aborted, slot.signal, []));
                                if (!duplicate) {
                                    slot.once = once;
                                    slot.signal = signal;
                                    if (queue && !slot.added) queue.listeners++;
                                    if (queue && signal) loseDelivery(queue);
                                    slot.added = true;
                                    // A one-shot listener can also remain registered for the whole capture.
                                    slot.entry = register("event_listener", null, null, true);
                                    if (signal) note(gaps.abort);
                                }
                            }
                        } catch {}
                        return result;
                    } finally {
                        if (--slot.pending === 0 && !slot.added) __traceMapDelete(keys, key);
                    }
                }
            });
            proto.addEventListener = listenerProxy(listen, true);
            proto.removeEventListener = listenerProxy(unlisten, false);
            if (eventType && proto.dispatchEvent === dispatch) {
                proto.dispatchEvent = new __Proxy(dispatch, {
                    apply: function __traceDispatch(fn, owner, args) {
                        const session = activeCapture(), event = args[0];
                        let origin, previous;
                        try {
                            if (session?.enabled) {
                                apply(eventType, event, []);
                                previous = __traceWeakGet(dispatches, event);
                                const attribution = __traceCaller();
                                origin = { parent:currentEvent, caller:attribution.primary_caller,
                                    id:retainAsync(session, { parent_event_id:currentEvent ?? null,
                                        async_context_id:currentAsyncId ?? null, async_kind:"event_dispatch",
                                        phase:"invoked", caller_stack:attribution.caller_stack && __arraySlice(attribution.caller_stack, 0, 1) }) };
                                __traceWeakSet(dispatches, event, origin);
                            }
                        } catch {}
                        try {
                            return apply(fn, owner, args);
                        } finally {
                            if (origin) {
                                if (previous) __traceWeakSet(dispatches, event, previous);
                                else __traceWeakDelete(dispatches, event);
                            }
                        }
                    }
                });
            }
            return true;
        };
        const installAsync = () => {
            if (asyncInstalled) return;
            asyncInstalled = true;
            for (const [proto, methods] of [
                [window.Node?.prototype, ["appendChild", "insertBefore", "removeChild", "replaceChild"]],
                [window.Element?.prototype, ["setAttribute", "removeAttribute", "toggleAttribute",
                    "append", "prepend", "replaceChildren", "remove", "insertAdjacentHTML"]]
            ]) {
                for (const op of methods) wrap(proto, op, () => traceAsyncOperation("dom_mutation", op));
            }
            for (const op of ["play", "pause"]) {
                wrap(window.HTMLMediaElement?.prototype, op, () => traceAsyncOperation("media_operation", op),
                    () => traceAsyncOperation("media_operation", op));
            }
            const install = (key, native, kind) => {
                if (typeof native !== "function" || window[key] !== native) {
                    note(gaps.api);
                    return;
                }
                window[key] = new __Proxy(native, {
                    apply: function __traceSchedule(fn, receiver, args) {
                        const callback = args[0];
                        if (!activeCapture()?.enabled || typeof callback !== "function") return apply(fn, receiver, args);
                        let entry, id;
                        args[0] = function __traceScheduledCallback(...params) {
                            if (kind === "raf") __traceMapDelete(rafs, id);
                            return invoke(entry, callback, this, params);
                        };
                        id = apply(fn, receiver, args);
                        try {
                            entry = register(kind);
                            if (kind === "raf" && entry && __mapSize(rafs) < RAF_CAP) __traceMapSet(rafs, id, entry);
                        } catch {}
                        return id;
                    }
                });
            };
            install("requestAnimationFrame", nativeRaf, "raf");
            install("queueMicrotask", nativeMicrotask, "microtask");
            if (window.cancelAnimationFrame === nativeCancelRaf) {
                wrap(window, "cancelAnimationFrame", (_, args) => {
                    if (typeof args[0] !== "number" && typeof args[0] !== "string") return;
                    const id = __Number(args[0]) >>> 0;
                    const entry = __traceMapGet(rafs, id);
                    __traceMapDelete(rafs, id);
                    cancel(entry);
                });
            }
            if (typeof NativeChannel !== "function" || window.MessageChannel !== NativeChannel ||
                !nativePost || portPrototype.postMessage !== nativePost) {
                note(gaps.api);
                return;
            }
            window.MessageChannel = new __Proxy(NativeChannel, {
                construct: function __traceChannel(fn, args, newTarget) {
                    const channel = construct(fn, args, newTarget);
                    try {
                        if (activeCapture()?.enabled) {
                            const a = channelPort1 ? apply(channelPort1, channel, []) : __traceDescriptor(channel, "port1")?.value;
                            const b = channelPort2 ? apply(channelPort2, channel, []) : __traceDescriptor(channel, "port2")?.value;
                            const pair = (sender, receiver) => {
                                const queue = { __proto__:null, pending:null, lost:false, listeners:0, handler:false };
                                __traceWeakSet(outgoing, sender, queue);
                                __traceWeakSet(incoming, receiver, queue);
                            };
                            pair(a, b);
                            pair(b, a);
                        }
                    } catch { note(gaps.delivery); }
                    return channel;
                }
            });
            wrap(portPrototype, "postMessage", sender => {
                const queue = __traceWeakGet(outgoing, sender);
                const entry = register("message_channel");
                // A missed delivery (including messageerror) must never shift the
                // parent of a later message. Observe a single outstanding send
                // with an existing page handler. Attach no observer listeners.
                if (!entry || !queue || queue.lost || queue.pending ||
                    (!queue.handler && queue.listeners === 0)) {
                    loseDelivery(queue);
                    if (entry) note(gaps.delivery);
                    return;
                }
                queue.pending = entry;
            });
            const currentOnmessage = __traceDescriptor(portPrototype, "onmessage");
            if (onmessage?.get && onmessage?.set && currentOnmessage?.configurable &&
                currentOnmessage.get === onmessage.get && currentOnmessage.set === onmessage.set) {
                const handlers = new __WeakMap();
                __traceDefine(portPrototype, "onmessage", { ...currentOnmessage,
                    get() {
                        const callback = apply(onmessage.get, this, []);
                        const handler = __traceWeakGet(handlers, this);
                        return handler && handler.wrapper === callback ? handler.callback : callback;
                    },
                    set(callback) {
                        const queue = __traceWeakGet(incoming, this);
                        if (!queue) return apply(onmessage.set, this, [callback]);
                        if (typeof callback !== "function") {
                            const result = apply(onmessage.set, this, [callback]);
                            queue.handler = false;
                            if (queue.listeners === 0) loseDelivery(queue);
                            __traceWeakDelete(handlers, this);
                            return result;
                        }
                        let entry;
                        const wrapper = function __tracePortMessage(event) {
                            const delivery = messageEntry(this, event);
                            return invoke(entry ?? delivery, callback, this, arguments,
                                delivery && { id:delivery.registered, parent:delivery.parent, caller:delivery.caller });
                        };
                        const result = apply(onmessage.set, this, [wrapper]);
                        try { entry = register("message_channel", null, null, true); } catch {}
                        queue.handler = true;
                        __traceWeakSet(handlers, this, { callback, wrapper });
                        return result;
                    }
                });
            }
        };
        const lifecycle = (limit, drain) => {
            if (!capture?.enabled) return null;
            const count = __min(capture.total - capture.drained, limit);
            const first_index = capture.drained;
            const events = __snap({length:count}, (_, i) => {
                const index = (capture.drained + i) % ASYNC_CAP;
                const row = { ...capture.rows[index] };
                if (drain) capture.rows[index] = undefined;
                return row;
            });
            if (drain) capture.drained += count;
            const loss = __traceLoss(capture.snapshotDropped, 0);
            __traceBudgetCallers(events, 8 * 1024);
            return {
                events, caller_stacks:__traceStackPool.forRows(events),
                ...loss,
                total_events:capture.total, dropped_count:capture.snapshotDropped, truncated:capture.snapshotDropped > 0,
                first_index, next_index:first_index + count,
                remaining:capture.total - first_index - count,
                dropped_range:capture.droppedRange && { ...capture.droppedRange },
                unobserved_reasons:__arrayMap(__arrayFilter(reasons, reason =>
                    __traceWeakSetHas(capture.reasons, reason)), reason => reason.name)
            };
        };
        const nativeBatch = (ack, limit, stop) => {
            const session = capture;
            const depth = session.total - ack;
            const cap = __min(limit, depth >= 4096 ? 4096 : depth >= 1024 ? 1024 : 256);
            const events = [];
            let cursor = ack, bytes = 0, dwell = session.maxDwell;
            const now = __elapsed();
            const append = row => {
                const size = encodeAsync(__stringify(row)).length + 1;
                if (events.length === cap || bytes + size > ASYNC_DRAIN_BYTES) return false;
                bytes += size;
                dwell = __max(dwell, now - row.t_ms);
                __arrayPush(events, { ...row });
                return true;
            };
            if (cursor < session.drained) {
                const anchors = __arraySort(__mapRows(session.long_lived_registrations, (_, index) => index),
                    (a, b) => a - b);
                let blocked = false;
                for (let i = 0; i < anchors.length; i++) {
                    const index = anchors[i];
                    if (index < cursor || index >= session.drained) continue;
                    cursor = index;
                    if (!append(__traceMapGet(session.long_lived_registrations, index))) {
                        blocked = true;
                        break;
                    }
                    cursor++;
                }
                // A full reply can resume at the next recoverable anchor.
                if (!blocked) cursor = session.drained;
            }
            while (cursor >= session.drained && cursor < session.total &&
                   append(session.rows[cursor % ASYNC_CAP])) cursor++;
            const skipped = cursor - ack - events.length;
            session.nativeDropped += skipped;
            session.nativeDelivered += events.length;
            session.maxDwell = dwell;
            if (events.length) {
                session.batches++;
                session.maxBatch = __max(session.maxBatch, events.length);
            }
            const remaining = session.total - cursor;
            const dropped = session.nativeDropped;
            return {
                events, first_index:ack, next_index:cursor, skipped, remaining, pending_count:remaining,
                ...__traceLoss(dropped, 0),
                total_events:session.total, dropped_count:dropped, truncated:dropped > 0,
                capture_completed:stop && remaining === 0,
                lossless:remaining === 0 && dropped === 0,
                drain_rate_per_sec:now > session.started ? session.nativeDelivered * 1000 / (now - session.started) : 0,
                max_dwell_ms:dwell, drain_batches_count:session.batches, max_batch_size:session.maxBatch,
                dropped_range:skipped ? session.nativeDropRange && { ...session.nativeDropRange } : null,
                unobserved_reasons:__arrayMap(__arrayFilter(reasons, reason =>
                    __traceWeakSetHas(session.reasons, reason)), reason => reason.name)
            };
        };
        const PINNED_TIMERS = 128;
        const TAIL_TIMERS = 872;
        const initialTimers = [];
        const recentTimers = new __Array(TAIL_TIMERS);
        let nextTimer = 0;
        let recentTimerCount = 0;
        let droppedLongTimers = 0;
        let droppedLongTimersRange = null;
        let activeTimerId = null;
        const timersById = new __Map();
        const timerCallerCache = new __WeakMap();
        const dataConsumptions = [];
        let totalLongTimers = 0;
        const record = (rows, fields) => {
            const t = __elapsed();
            if (rows.length === 40) __arrayShift(rows);
            __arrayPush(rows, __traceFreeze({ ...fields, t_ms:__round(t), epoch_ms:__round(__origin + t) }));
        };
        const consumptionUrl = rawUrl => {
            try {
                const url = new __traceUrlConstructor(rawUrl);
                const path = __traceApply(__traceUrlOrigin, url, []) + __traceUrlPath(__traceApply(__traceUrlPathname, url, []));
                if (__isHttpUrl(url) &&
                    path.length < 512) return path;
            } catch {}
            return null;
        };
        __traceDefine(window, "__zeusQaRuntimeDiag", {
            value: __traceFreeze({
                configure(id, minimum, enabled, lifetime, early) {
                    if (!__traceId(id) || !__safeInteger(minimum) || minimum < 0 || minimum > 60000 ||
                        !__finite(lifetime) || lifetime <= 0 || lifetime > 120000) return false;
                    if (activeCapture()) return false;
                    const started = __elapsed();
                    capture = { __proto__:null, id, minimum, enabled:enabled === true, started, until:started + lifetime,
                        total:0, drained:0, snapshotDropped:0, nativeAck:0, nativeDropRange:null,
                        nativeDropped:0, nativeDelivered:0, maxDwell:0, batches:0, maxBatch:0,
                        long_lived_registrations:new __Map(),
                        timerTotal:0, timerDropped:0, rows:__setPrototype(new __Array(ASYNC_CAP), null),
                        reasons:new __WeakSet(), droppedRange:null };
                    if (!intervalInstalled) {
                        intervalInstalled = window.setInterval === nativeInterval && installTimer("setInterval");
                    }
                    if (capture.enabled) {
                        note(gaps.promise);
                        note(gaps.crossRealm);
                        if (!early) note(gaps.late);
                        if (early && !listenersInstalled) {
                            try { listenersInstalled = installListeners(); } catch {}
                        }
                        if (!listenersInstalled) note(gaps.listeners);
                        if (!intervalInstalled) note(gaps.api);
                        try { installAsync(); } catch { note(gaps.api); }
                    }
                    return true;
                },
                stop(id) { if (capture?.id === id) capture.until = -1; },
                get capture_id() { return capture?.id; },
                get min_timer_ms() { return capture?.minimum ?? 250; },
                get captured_timers() {
                    if (!capture) return null;
                    return { total_events:capture.timerTotal, dropped_count:capture.timerDropped,
                        truncated:capture.timerDropped > 0 };
                },
                get async_lifecycle() { return lifecycle(ASYNC_CAP, false); },
                drainAsyncLifecycle(id, limit = 4096, stop = false, ack = null) {
                    if (id !== capture?.id || !capture.enabled || !__safeInteger(limit) ||
                        limit < 1 || limit > ASYNC_CAP) return null;
                    if (stop) capture.until = -1;
                    if (ack === null) return lifecycle(limit, true);
                    if (!__safeInteger(ack) || ack < 0 || ack > capture.total) return null;
                    // Keep one compact reply until native collection acknowledges it.
                    // Overwrites of rows already in that reply are excluded from the
                    // next loss range, even if the page fills before the ack arrives.
                    if (capture.nativeReply) {
                        if (ack === capture.nativeAck) return capture.nativeReply;
                        if (ack !== capture.nativeReply.next_index) return null;
                        capture.nativeReply = null;
                    }
                    capture.nativeAck = ack;
                    while (capture.drained < ack) capture.rows[capture.drained++ % ASYNC_CAP] = undefined;
                    const batch = nativeBatch(ack, limit, stop);
                    if (batch.next_index > ack) {
                        if (batch.next_index >= capture.drained) capture.nativeDropRange = null;
                        capture.nativeReply = batch;
                    }
                    return batch;
                },
                get long_timers() { return this.long_timers_summary.events; },
                get long_timers_summary() {
                    const rows = __arraySlice(initialTimers);
                    const loss = __traceLoss(droppedLongTimers, initialTimers.length);
                    const start = (nextTimer + recentTimers.length - recentTimerCount) % recentTimers.length;
                    for (let i = 0; i < recentTimerCount; i++) {
                        __arrayPush(rows, recentTimers[(start + i) % recentTimers.length]);
                    }
                    // Bound supplemental request details independently of timer retention.
                    let requestBytes = 96 * 1024;
                    const events = __traceBudgetCallers(__arrayMap(rows, timer => {
                        const { triggered_requests, ...row } = timer;
                        row.t_ms = __round(row.t_ms);
                        for (let i = 0; i < (triggered_requests?.length ?? 0); i++) {
                            const request = triggered_requests[i];
                            const bytes = __stringify(request).length + 1;
                            if (bytes > requestBytes) {
                                row.triggered_requests_truncated = true;
                                loss.truncated_fields_count++;
                                __traceOmit(loss, "triggered_requests");
                                break;
                            }
                            requestBytes -= bytes;
                            __arrayPush((row.triggered_requests ??= []), { ...request });
                        }
                        return row;
                    }), 32 * 1024);
                    return { events, dropped_count: droppedLongTimers, ...loss };
                },
                get total_long_timers() { return totalLongTimers; },
                get dropped_long_timers() { return droppedLongTimers; },
                get dropped_long_timers_range() { return droppedLongTimersRange && { ...droppedLongTimersRange }; },
                get data_consumptions() { return __arrayMap(dataConsumptions, row => ({ ...row })); }
            })
        });
        const installTimer = method => {
            const original = window[method];
            if (typeof original !== "function") return false;
            const interval = method === "setInterval";
            window[method] = new __Proxy(original, {
                apply: function __traceTimerApply(native, receiver, args) {
                    const session = activeCapture();
                    if (interval && !session) return apply(native, receiver, args);
                    const callback = args[0];
                    const delay = args[1];
                    // Native handles string callbacks and delays with custom coercion.
                    if (typeof callback !== "function" ||
                        (delay !== undefined && delay !== null && typeof delay !== "boolean" &&
                         typeof delay !== "number" && typeof delay !== "string")) {
                        if (session?.enabled) note(gaps.timerArguments, session);
                        return apply(native, receiver, args);
                    }
                    const delayMs = __max(0, delay | 0);
                    if (delayMs < (session?.minimum ?? 250)) return apply(native, receiver, args);
                    let scheduled, attribution, wrapped, id, entry, observedRow;
                    try {
                        scheduled = __elapsed();
                        if (__traceWeakHas(timerCallerCache, callback)) {
                            attribution = __traceWeakGet(timerCallerCache, callback);
                        } else {
                            attribution = __traceCaller();
                            __traceWeakSet(timerCallerCache, callback, attribution);
                        }
                        wrapped = function __traceTimerCallback(...params) {
                            const prev = activeTimerId;
                            activeTimerId = null;
                            try {
                                const row = __traceMapGet(timersById, id);
                                if (row && row === observedRow && (row.status === "pending" ||
                                    (interval && row.status === "fired"))) {
                                    const now = __elapsed();
                                    if (row.status === "pending") {
                                        row.status = "fired";
                                        row.fired_epoch_ms = __round(__origin + now);
                                        row.actual_delay_ms = __round(now - scheduled);
                                    }
                                    activeTimerId = id;
                                }
                            } catch {}
                            try {
                                return invoke(entry, callback, this, params);
                            } finally {
                                activeTimerId = prev;
                            }
                        };
                        args[0] = wrapped;
                    } catch {}
                    id = apply(native, receiver, args);
                    try {
                        if (wrapped && __safeInteger(id) && id > 0) {
                            entry = register("timer", delayMs, attribution, interval);
                            const row = {
                                timer_id:id, scheduled_epoch_ms:__round(__origin + scheduled),
                                t_ms:scheduled, delay_ms:delayMs, caller:attribution.caller ?? "unknown",
                                caller_stack:attribution.caller_stack, primary_caller:attribution.primary_caller, status:"pending",
                                fired_epoch_ms:null, actual_delay_ms:null, cleared_epoch_ms:null,
                                ...(session ? { capture_id:session.id } : {}),
                                ...(interval ? { timer_kind:"interval" } : {})
                            };
                            observedRow = row;
                            if (session) session.timerTotal++;
                            __traceDefine(row, "entry", {value:entry});
                            if (initialTimers.length < PINNED_TIMERS) {
                                __arrayPush(initialTimers, row);
                            } else {
                                const oldest = recentTimers[nextTimer];
                                if (oldest) {
                                    if (capture && oldest.capture_id === capture.id) capture.timerDropped++;
                                    if (__traceMapGet(timersById, oldest.timer_id) === oldest) __traceMapDelete(timersById, oldest.timer_id);
                                    droppedLongTimers++;
                                    droppedLongTimersRange = includeDroppedEpoch(
                                        droppedLongTimersRange, oldest.scheduled_epoch_ms);
                                } else {
                                    recentTimerCount++;
                                }
                                recentTimers[nextTimer] = row;
                                nextTimer = (nextTimer + 1) % recentTimers.length;
                            }
                            __traceMapSet(timersById, id, row);
                            totalLongTimers++;
                        }
                    } catch {}
                    return id;
                }
            });
            return true;
        };
        try { installTimer("setTimeout"); } catch {}
        // Both native clear methods accept IDs returned by setTimeout.
        for (const method of ["clearTimeout", "clearInterval"]) {
            wrap(window, method, (_, args) => {
                const id = args[0];
                if (typeof id !== "number" && typeof id !== "string") return;
                const row = __traceMapGet(timersById, __Number(id) | 0);
                if (row?.status === "pending" ||
                    (row?.status === "fired" && __traceHasOwn(row, "timer_kind"))) {
                    if (row.status === "pending") row.status = "cleared";
                    if (row.cleared_epoch_ms !== null) return;
                    row.cleared_epoch_ms = __round(__origin + __elapsed());
                    cancel(row.entry);
                }
            });
        }

        const requestPrototype = window.Request?.prototype;
        const requestUrl = requestPrototype && __traceDescriptor(requestPrototype, "url")?.get;
        const requestMethod = requestPrototype && __traceDescriptor(requestPrototype, "method")?.get;
        const requestMetadata = (method, input) => {
            if (typeof method !== "string" || method.length > 7) return null;
            method = __upper(method);
            if (!__test(/^(GET|HEAD|POST|PUT|PATCH|DELETE|OPTIONS|CONNECT|TRACE)$/, method)) return null;
            const href = typeof input === "string" ? input : apply(__traceUrlHref, input, []);
            const url = new __traceUrlConstructor(href, document.baseURI || location.href);
            if (!__isHttpUrl(url)) return null;
            return { method, url: __slice((__traceApply(__traceUrlOrigin, url, []) + __traceUrlPath(__traceApply(__traceUrlPathname, url, []))), 0, 512) };
        };
        const activeTimer = () => {
            const timer = activeTimerId === null ? null : __traceMapGet(timersById, activeTimerId);
            if (timer && (timer.triggered_requests?.length ?? 0) < 8) return timer;
        };
        const recordTriggeredRequest = (timer, request, t, op) => {
            const link = traceAsyncOperation("network_operation", op, request);
            if (timer && request && (timer.triggered_requests?.length ?? 0) < 8) {
                __arrayPush((timer.triggered_requests ??= []), {
                    ...request, ...link, t_ms:__round(t), epoch_ms:__round(__origin + t)
                });
            }
        };
        wrap(window, "fetch", (_, args) => {
            const input = args[0], init = args[1];
            const timer = activeTimer();
            if (!timer && !currentEvent) return;
            let method = "GET";
            let url = input;
            if (requestUrl && typeof input === "object" && input !== null) {
                try {
                    url = apply(requestUrl, input, []);
                    method = apply(requestMethod, input, []);
                } catch {} // A URL object is handled by requestMetadata.
            }
            if (init != null) {
                if (!timer || currentEvent) {
                    return recordTriggeredRequest(timer, null, __elapsed(), "fetch");
                }
                // Avoid invoking accessors or repeating the browser's argument coercion.
                const descriptor = __traceDescriptor(init, "method");
                if (descriptor) {
                    if (!("value" in descriptor)) return recordTriggeredRequest(timer, null, __elapsed(), "fetch");
                    if (descriptor.value !== undefined) method = descriptor.value;
                } else if ("method" in __Object(init)) {
                    return recordTriggeredRequest(timer, null, __elapsed(), "fetch");
                }
            }
            let metadata;
            try { metadata = requestMetadata(method, url); } catch {}
            recordTriggeredRequest(timer, metadata, __elapsed(), "fetch");
        });

        const responsePrototype = window.Response?.prototype;
        const responseUrl = responsePrototype && __traceDescriptor(responsePrototype, "url")?.get;
        const streams = new __WeakMap();
        const readers = new __WeakMap();
        try {
            const descriptor = __traceDescriptor(responsePrototype, "body");
            __traceDefine(responsePrototype, "body", {
                ...descriptor,
                get: new __Proxy(descriptor.get, {
                    apply: function __traceResponseBodyApply(native, response, args) {
                        const stream = apply(native, response, args);
                        try {
                            if (stream && !__traceWeakHas(streams, stream)) {
                                const url = consumptionUrl(apply(responseUrl, response, []));
                                __traceWeakSet(streams, stream, { kind:"stream_read", url,
                                    outcome_status:"unobserved", read_count:0 });
                            }
                        } catch {}
                        return stream;
                    }
                })
            });
        } catch {}
        wrap(window.ReadableStream?.prototype, "getReader", (stream, _, reader) => {
            const row = __traceWeakGet(streams, stream);
            if (row) __traceWeakSet(readers, reader, row);
        });
        // Reactions would change which Promise the host reports as unhandled,
        // or when it reports it. Observe calls and return the native Promise verbatim.
        wrap(window.ReadableStreamDefaultReader?.prototype, "read", reader => {
            const row = __traceWeakGet(readers, reader);
            if (!row) return;
            const t = __elapsed();
            const epoch = __round(__origin + t);
            row.first_epoch_ms ??= epoch;
            row.last_epoch_ms = epoch;
            row.epoch_ms = epoch;
            row.t_ms = __round(t);
            row.read_count++;
            const previous = __arrayIndexOf(dataConsumptions, row);
            if (previous >= 0) __removeAt(dataConsumptions, previous);
            else if (dataConsumptions.length === 40) __arrayShift(dataConsumptions);
            __arrayPush(dataConsumptions, row);
        });
        wrap(responsePrototype, "arrayBuffer", response => {
            record(dataConsumptions, { kind:"fetch_arraybuffer",
                url:consumptionUrl(apply(responseUrl, response, [])), outcome_status:"unobserved" });
        });
        const xhrs = new __WeakSet();
        const xhrPrototype = window.XMLHttpRequest?.prototype;
        const xhrRequests = new __WeakMap();
        const xhrResponseType = __getter(xhrPrototype, "responseType");
        const xhrResponse = __getter(xhrPrototype, "response");
        const xhrResponseUrl = __getter(xhrPrototype, "responseURL");
        const blobSize = __getter(window.Blob?.prototype, "size");
        const arrayBufferSize = __getter(ArrayBuffer.prototype, "byteLength");
        try {
            xhrPrototype.open = new __Proxy(xhrPrototype.open, {
                apply: function __traceXhrOpenApply(native, xhr, args) {
                    let previous, entry;
                    try {
                        previous = __traceWeakGet(xhrRequests, xhr);
                        entry = {};
                        __traceWeakSet(xhrRequests, xhr, entry);
                        // open can synchronously call a ready-state handler that sends the request.
                        entry.request = requestMetadata(args[0], args[1]);
                    } catch {}
                    try {
                        return apply(native, xhr, args);
                    } catch (error) {
                        try {
                            if (entry && __traceWeakGet(xhrRequests, xhr) === entry) {
                                if (previous) __traceWeakSet(xhrRequests, xhr, previous);
                                else __traceWeakDelete(xhrRequests, xhr);
                            }
                        } catch {}
                        throw error;
                    }
                }
            });
        } catch {}
        const watchXhr = xhr => {
            if (__traceWeakSetHas(xhrs, xhr)) return;
            apply(listen, xhr, ["load", event => {
                try {
                    if (!event.isTrusted) return;
                    const type = __readGetter(xhrResponseType, xhr, "responseType");
                    if (type !== "arraybuffer" && type !== "blob") return;
                    const binary = __readGetter(xhrResponse, xhr, "response");
                    if (!binary) return;
                    const byteLength = type === "blob" ? __readGetter(blobSize, binary, "size")
                        : __readGetter(arrayBufferSize, binary, "byteLength");
                    if (!__safeInteger(byteLength) || byteLength < 0) return;
                    record(dataConsumptions, { kind:"xhr_binary", url:consumptionUrl(__readGetter(xhrResponseUrl, xhr, "responseURL")),
                        byte_length:byteLength, first_epoch_ms:__traceWeakGet(xhrRequests, xhr)?.sent_epoch_ms });
                } catch {}
            }, { capture:true, passive:true }]);
            __traceWeakSetAdd(xhrs, xhr);
        };
        try {
            xhrPrototype.send = new __Proxy(xhrPrototype.send, {
                apply: function __traceXhrSendApply(native, xhr, args) {
                    // Register before send for synchronous XHR as well.
                    try { watchXhr(xhr); } catch {}
                    let timer, request, t;
                    try {
                        timer = activeTimer();
                        t = __elapsed();
                        const entry = __traceWeakGet(xhrRequests, xhr);
                        if (entry) entry.sent_epoch_ms = __round(__origin + t);
                        request = entry?.request;
                    } catch {}
                    const result = apply(native, xhr, args);
                    try { recordTriggeredRequest(timer, request, t, "send"); } catch {}
                    return result;
                }
            });
        } catch {}
    }

    const mediaElement = HTMLMediaElement;
    const mediaPrototype = mediaElement.prototype;
    const src = __getter(mediaPrototype, "src");
    const currentSrc = __getter(mediaPrototype, "currentSrc");
    const mediaReady = __getter(mediaPrototype, "readyState");
    const mediaNetwork = __getter(mediaPrototype, "networkState");
    const mediaTime = __getter(mediaPrototype, "currentTime");
    if (!window.__zeusQaMediaPipeline) {
        const freeze = __traceFreeze;
        const min = __min;
        const mediaRing = new __Array(120);
        const mediaInit = [];
        const mediaInitOps = new __Set(["media_element_created", "src_assigned", "load_called",
            "loadedmetadata", "canplay", "playing", "addSourceBuffer", "createObjectURL",
            "attach_src", "reinit_src", "attach_src_object", "reinit_src_object", "load_reinit"]);
        let mediaLifecycleCount = 0, mediaRowsDropped = 0, mediaNavSeq = navSeq;
        let mediaNext = 0;
        let mediaSize = 0;
        let mediaDropped = 0;
        let bufferAppendsDropped = 0;
        let mediaDroppedRange = null;
        const bufferAppends = [];
        const newAppendSummary = () => ({
            total_count:0, total_bytes:0, first_append_epoch_ms:null, last_append_epoch_ms:null,
            by_mime:new __Map()
        });
        const pageAppends = newAppendSummary();
        const sessionAppends = new __Map();
        const countAppend = (summary, event) => {
            const bytes = event.byte_length ?? 0;
            summary.total_count++;
            summary.total_bytes += bytes;
            summary.first_append_epoch_ms ??= event.epoch_ms;
            summary.last_append_epoch_ms = event.epoch_ms;
            const byMime = summary.by_mime;
            let mime = event.mime ?? "unknown";
            if (!__traceMapHas(byMime, mime) && __mapSize(byMime) >= 15) mime = "other";
            const counts = __traceMapGet(byMime, mime) ?? { count:0, bytes:0 };
            counts.count++;
            counts.bytes += bytes;
            __traceMapSet(byMime, mime, counts);
        };
        const snapshotAppends = summary => {
            const by_mime = {};
            __mapForEach(summary.by_mime, (counts, mime) =>
                __traceDefine(by_mime, mime, { __proto__: null, value: { ...counts }, enumerable: true }));
            return { ...summary, by_mime };
        };
        const recordMedia = event => {
            event.t_ms ??= __round(__elapsed());
            event.epoch_ms ??= __round(__origin + event.t_ms);
            if (event.async_link || __arrayIncludes(["addSourceBuffer", "appendBuffer", "endOfStream"], event.op)) {
                const link = event.async_link ?? traceAsyncOperation("media_operation", event.op);
                delete event.async_link;
                if (link) {
                    event.parent_event_id = link.parent_event_id;
                    event.async_context_id = link.async_context_id;
                    if (event.causal_certainty) event.binding_causal_certainty = event.causal_certainty;
                    event.causal_certainty = link.causal_certainty;
                }
            }
            if (event.op === "appendBuffer") {
                const succeeded = event.outcome_status !== "threw";
                if (succeeded) countAppend(pageAppends, event);
                if (succeeded && event.session_id !== null) {
                    const summary = __traceMapGet(sessionAppends, event.session_id) ?? {
                        ...newAppendSummary(), media_source_id:event.media_source_id,
                        media_instance_id:event.media_instance_id, ownership_status:event.ownership_status
                    };
                    __traceMapDelete(sessionAppends, event.session_id);
                    if (__mapSize(sessionAppends) === 16) __traceMapDelete(sessionAppends, __mapNext(__mapKeys(sessionAppends)).value);
                    countAppend(summary, event);
                    __traceMapSet(sessionAppends, event.session_id, summary);
                }
                if (bufferAppends.length === 40) {
                    mediaDroppedRange = includeDroppedEpoch(mediaDroppedRange, bufferAppends[20].epoch_ms);
                    __removeAt(bufferAppends, 20);
                    bufferAppendsDropped++;
                }
                __arrayPush(bufferAppends, __traceFreeze(event));
                return;
            }
            if (mediaNavSeq !== navSeq) {
                mediaNavSeq = navSeq;
                mediaLifecycleCount = 0;
            }
            const early = mediaLifecycleCount++ < 12;
            freeze(event);
            if (mediaInit.length < 24 && (early || __traceSetHas(mediaInitOps, event.op ?? event.ev))) {
                __arrayPush(mediaInit, event);
            }
            if (mediaSize === mediaRing.length) {
                const oldest = mediaRing[mediaNext];
                mediaDropped++;
                if (!__arrayIncludes(mediaInit, oldest)) mediaRowsDropped++;
                mediaDroppedRange = includeDroppedEpoch(mediaDroppedRange, oldest.epoch_ms);
            }
            mediaRing[mediaNext] = event;
            mediaNext = (mediaNext + 1) % mediaRing.length;
            mediaSize = min(mediaSize + 1, mediaRing.length);
        };
        __traceDefine(window, "__zeusQaMediaPipeline", {
            value: __traceFreeze({
                get dropped() { return mediaDropped; },
                get buffer_appends_dropped() { return bufferAppendsDropped; },
                get dropped_range() { return mediaDroppedRange && { ...mediaDroppedRange }; },
                get pre_transition_session_id() { checkUrl(); return lastTransition?.pre_transition_session_id ?? null; },
                get awaiting_new_session() { checkUrl(); return lastTransition?.awaiting_new_session ?? false; },
                get buffer_appends() { return __arraySlice(bufferAppends); },
                get append_summary() {
                    return { ...snapshotAppends(pageAppends),
                        by_session:__mapRows(sessionAppends, (summary, session_id) => ({
                            session_id, ...snapshotAppends(summary)
                        })) };
                },
                get events() { return this.summary.events; },
                get dropped_events_count() { return mediaRowsDropped + bufferAppendsDropped; },
                get init_events_preserved() { return mediaInit.length; },
                get truncated_fields_count() { return this.summary.truncated_fields_count; },
                get omitted_fields() { return this.summary.omitted_fields; },
                get summary() {
                    const loss = __traceLoss(this.dropped_events_count, this.init_events_preserved);
                    const rows = __arraySlice(mediaInit);
                    const oldest = (mediaNext + mediaRing.length - mediaSize) % mediaRing.length;
                    for (let i = 0; i < mediaSize; i++) {
                        const row = mediaRing[(oldest + i) % mediaRing.length];
                        if (!__arrayIncludes(mediaInit, row)) __arrayPush(rows, row);
                    }
                    return { events: __traceBudgetCallers(rows, 48 * 1024), ...loss };
                }
            })
        });

        const isFiniteNumber = __finite;
        const finite = n => isFiniteNumber(n) ? n : null;
        const mediaError = message => {
            if (typeof message !== "string" || !message) return null;
            // Keep Chromium's category. Details can contain URLs or media bytes.
            const category = __exec(/^(?:PIPELINE_ERROR|DEMUXER_ERROR|DECODER_ERROR|MEDIA_ERR)_[A-Z_]{1,60}(?=[:\s]|$)/, message)?.[0];
            return category ? category + (category === message ? "" : ": [redacted]") : "[redacted]";
        };
        const instances = new __WeakMap();
        const sourceMeta = new __WeakMap();
        const bufferMeta = new __WeakMap();
        const objectUrlToSource = new __Map();
        const sourceForUrl = url => __traceMapGet(objectUrlToSource, url);
        const forgetUrl = url => __traceMapDelete(objectUrlToSource, url);
        const MediaRef = WeakRef;
        const deref = Function.call.bind(MediaRef.prototype.deref);
        const ownerOf = state => state?.media ? deref(state.media) : null;
        const prototype = window.MediaSource?.prototype;
        const sourceReadyState = prototype && __traceDescriptor(prototype, "readyState")?.get;
        const exceptionName = window.DOMException &&
            __traceDescriptor(window.DOMException.prototype, "name")?.get;
        const sourceState = source => {
            let state = __traceWeakGet(sourceMeta, source);
            if (!state) {
                state = { id:"ms_" + ++nextSource, media:null, ownership:"unknown", closeSeq:0,
                    watching:false, endReason:undefined, ended:false, bufferError:false };
                __traceWeakSet(sourceMeta, source, state);
            }
            return state;
        };
        const isSource = value => {
            if (__traceWeakGet(sourceMeta, value)) return true;
            try {
                if (sourceReadyState) { apply(sourceReadyState, value, []); return true; }
            } catch {}
            return false;
        };
        const instanceFor = media => {
            let instance = __traceWeakGet(instances, media);
            if (!instance) {
                instance = { id:"m" + ++nextInstance, session:null, last:null, source:null, objectUrl:null };
                __traceWeakSet(instances, media, instance);
            }
            return instance;
        };
        const bindings = source => {
            const state = __traceWeakGet(sourceMeta, source);
            const instance = __traceWeakGet(instances, ownerOf(state));
            return {
                media_source_id:state?.id ?? null,
                media_instance_id:instance?.id ?? null,
                session_id:instance?.session?.source === source ? instance?.session?.id ?? null : null,
                ownership_status:instance ? state.ownership : "unknown"
            };
        };
        const bindSource = (media, source, objectUrl) => {
            const instance = instanceFor(media);
            if (instance.source && instance.source !== source) {
                const previous = __traceWeakGet(sourceMeta, instance.source);
                if (ownerOf(previous) === media) {
                    previous.media = null;
                    previous.ownership = "unknown";
                }
            }
            instance.source = source;
            instance.objectUrl = objectUrl;
            if (source) {
                const state = sourceState(source);
                const other = __traceWeakGet(instances, ownerOf(state));
                if (other && other !== instance) {
                    other.source = null;
                    other.objectUrl = null;
                }
                state.media = new MediaRef(media);
                state.ownership = "confirmed";
            }
        };
        const srcObject = __getter(mediaPrototype, "srcObject");
        const mediaBuffered = __getter(mediaPrototype, "buffered");
        const mediaDuration = __getter(mediaPrototype, "duration");
        const mediaErrorValue = __getter(mediaPrototype, "error");
        const mediaErrorCode = __getter(window.MediaError?.prototype, "code");
        const mediaErrorMessage = __getter(window.MediaError?.prototype, "message");
        const localName = __getter(window.Element?.prototype, "localName");
        const timeRanges = window.TimeRanges?.prototype;
        const rangeEnd = timeRanges?.end;
        const rangeLength = __getter(timeRanges, "length");
        const bufferedEndOf = ranges => {
            const length = ranges && __readGetter(rangeLength, ranges, "length");
            return rangeEnd && length ? finite(apply(rangeEnd, ranges, [length - 1])) : null;
        };
        const elementPrototype = window.Element?.prototype;
        const getAttribute = elementPrototype?.getAttribute;
        const mediaGetters = __arrayMap(["readyState", "networkState", "paused", "currentTime"], field => __traceDescriptor(mediaPrototype, field)?.get);
        const objectUrlKey = url => __split(url, '#', 1)[0];
        const stateKeys = __keys;
        const round = __round;
        const isError = Error.isError;
        const getPrototype = __getPrototype;
        const typeErrorPrototype = TypeError.prototype;
        const refreshBinding = (media, lifecycle = null) => {
            const object = srcObject ? apply(srcObject, media, []) : null;
            if (object != null) {
                bindSource(media, isSource(object) ? object : null, null);
                return;
            }
            const instance = instanceFor(media);
            const assigned = src ? apply(src, media, []) : null;
            const current = lifecycle && currentSrc ? apply(currentSrc, media, []) : null;
            const selected = lifecycle === "loadedmetadata" ? current || assigned : assigned || current;
            const url = selected == null ? null : objectUrlKey(selected);
            const source = sourceForUrl(url) ??
                (url && url === instance.objectUrl ? instance.source : null);
            bindSource(media, source, source ? url : null);
        };
        const mediaSnapshot = media => {
            // Captured getters brand-check the receiver without invoking page accessors.
            if (!src) return null;
            const assigned = apply(src, media, []);
            const attribute = getAttribute ? apply(getAttribute, media, ["src"]) : assigned;
            const object = srcObject ? apply(srcObject, media, []) : null;
            const instance = instanceFor(media);
            const hasSrc = !!attribute;
            const srcKind = !hasSrc ? "none" : __startsWith(assigned, "blob:") ? "blob" :
                (__startsWith(assigned, "http:") || __startsWith(assigned, "https:")) ? "http" : "other";
            const url = srcKind === "blob" ? objectUrlKey(assigned) : null;
            const tracked = url ? sourceForUrl(url) : null;
            const retained = url && url === instance.objectUrl ? instance.source : null;
            const source = object != null ? (isSource(object) ? object : null) : tracked ?? retained;
            const urlBasis = tracked ? "object_url_binding" :
                retained ? "retained_object_url_binding" : "untracked_src_url";
            const read = index => mediaGetters[index] ? apply(mediaGetters[index], media, []) : null;
            const currentTime = read(3);
            return { instance, urlBasis, state:freeze({
                has_src:hasSrc, src_kind:srcKind, has_src_object:object != null,
                media_source_id:source ? sourceState(source).id : null,
                ready_state:read(0), network_state:read(1), paused:read(2),
                current_time_ms:currentTime === null ? null : finite(currentTime * 1000),
                playback_session_id:instance.session?.id ?? null
            }) };
        };
        const __traceLifecycleError = error => {
            let name;
            try { if (exceptionName) name = apply(exceptionName, error, []); } catch {}
            switch (name) {
                case "InvalidStateError": case "NotFoundError": case "NotSupportedError":
                case "InvalidAccessError": case "QuotaExceededError": case "SecurityError":
                case "AbortError": return name;
            }
            if (!isError?.(error)) return "UnknownError";
            return getPrototype(error) === typeErrorPrototype ? "TypeError" : "Error";
        };
        const __traceLifecycleResult = (context, key, args, t, status, async_link, error) => {
            const { media, before, source, buffer } = context;
            let after = null;
            if (media) {
                if (status === "ok" && (key === "src" || key === "srcObject" ||
                    key === "setAttribute" || key === "removeAttribute")) refreshBinding(media);
                after = mediaSnapshot(media);
            }
            const srcChange = key === "src" || key === "setAttribute" || key === "removeAttribute";
            let op = key;
            let basis = "direct_api_call";
            if (srcChange || key === "srcObject") {
                const field = srcChange ? "has_src" : "has_src_object";
                const hadValue = before?.state[field];
                const hasValue = status === "ok" ? after?.state[field] : key !== "removeAttribute" &&
                    (srcChange ? args[key === "src" ? 0 : 1] !== "" : args[0] != null);
                op = (hasValue ? hadValue ? "reinit_" : "attach_" : "detach_") +
                    (srcChange ? "src" : "src_object");
                basis = !srcChange ? "src_object_binding" :
                    status === "failed" && hasValue ? "untracked_src_url" :
                    (hasValue ? after : before)?.urlBasis ?? "untracked_src_url";
            } else if (key === "revokeObjectURL") {
                op = "revoke_object_url";
                basis = "object_url_binding";
            } else if (key === "removeSourceBuffer") {
                op = "remove_source_buffer";
                if (buffer?.source === source && buffer.attached) basis = "buffer_membership";
            } else {
                op = "load_reinit";
            }
            const beforeState = before?.state ?? null;
            const afterState = after?.state ?? null;
            const diff = {};
            if (beforeState && afterState) {
                const fields = stateKeys(beforeState);
                for (let i = 0; i < fields.length; i++) {
                    const field = fields[i];
                    if (beforeState[field] !== afterState[field]) diff[field] = afterState[field];
                }
            }
            recordMedia({ kind:"media_lifecycle", op, async_link, t_ms:round(t), epoch_ms:round(__origin + t),
                media_instance_id:before?.instance.id ?? null,
                media_source_id:source ? sourceState(source).id : afterState?.media_source_id ?? null,
                previous_media_source_id:beforeState?.media_source_id ?? null,
                playback_session_id:afterState?.playback_session_id ?? null,
                previous_session_id:beforeState?.playback_session_id ?? null,
                ...(buffer ? { source_buffer_id:buffer.id } : {}),
                before_state:beforeState, after_state:afterState, state_diff:freeze(diff),
                causal_certainty:basis === "untracked_src_url" ? "unknown" :
                    basis === "retained_object_url_binding" ? "inferred" : "confirmed",
                causal_basis:basis, status, ...(status === "failed" ? { error_name:__traceLifecycleError(error) } : {}),
                ...__traceCaller()
            });
        };
        const observeLifecycle = (owner, key, prepare, slot = "value") => {
            try {
                const descriptor = __traceDescriptor(owner, key);
                __traceDefine(owner, key, {
                    ...descriptor,
                    [slot]:new __Proxy(descriptor[slot], {
                        apply: function __traceLifecycleApply(native, receiver, args) {
                            let context, t, link;
                            try {
                                link = traceAsyncOperation("media_operation", key);
                                context = prepare(receiver, args);
                                if (context) t = __elapsed();
                            } catch {}
                            let result;
                            try { result = apply(native, receiver, args); }
                            catch (error) {
                                try { if (t !== undefined) __traceLifecycleResult(context, key, args, t, "failed", link, error); } catch {}
                                throw error;
                            }
                            try {
                                if (key === "revokeObjectURL" && typeof args[0] === "string") {
                                    forgetUrl(objectUrlKey(args[0]));
                                }
                                if (t !== undefined) __traceLifecycleResult(context, key, args, t, "ok", link);
                            } catch {}
                            if (key === "removeSourceBuffer" && context?.buffer && context.buffer.source === receiver) {
                                context.buffer.attached = false;
                            }
                            return result;
                        }
                    })
                });
            } catch {}
        };
        let nextSource = 0;
        let nextInstance = 0;
        let nextSession = 0;
        let nextBuffer = 0;
        const forMedia = media => {
            const before = mediaSnapshot(media);
            return before && { media, before };
        };
        const forSource = (source, buffer) => {
            const media = ownerOf(sourceState(source));
            return { source, buffer, media, before:media ? mediaSnapshot(media) : null };
        };
        for (const field of ["src", "srcObject"]) observeLifecycle(mediaPrototype, field, forMedia, "set");
        observeLifecycle(mediaPrototype, "load", forMedia);
        for (const key of ["setAttribute", "removeAttribute"]) {
            // Web IDL owns string coercion. Inspect only names already provided as strings.
            observeLifecycle(elementPrototype, key, (media, args) => {
                const name = args[0];
                return typeof name === "string" && name.length === 3 && __lower(name) === "src" ? forMedia(media) : null;
            });
        }
        observeLifecycle(__traceUrlConstructor, "revokeObjectURL", (_, args) => {
            const url = args[0];
            const source = prototype && typeof url === "string" && sourceForUrl(objectUrlKey(url));
            return source ? forSource(source) : null;
        });
        if (prototype) {
            wrap(__traceUrlConstructor, "createObjectURL", (_, args, url) => {
                const object = args[0];
                if (!isSource(object)) return;
                sourceState(object);
                if (__mapSize(objectUrlToSource) === 64) __traceMapDelete(objectUrlToSource, __mapNext(__mapKeys(objectUrlToSource)).value);
                __traceMapSet(objectUrlToSource, url, object);
            });

            observeLifecycle(prototype, "removeSourceBuffer", (source, args) => {
                if (!isSource(source)) return null;
                return forSource(source, __traceWeakGet(bufferMeta, args[0]));
            });
        }
        wrap(document, "createElement", (_, __, element) => {
            const tag = __readGetter(localName, element, "localName");
            if (tag !== "video" && tag !== "audio") return;
            recordMedia({
                kind: "media_element", tag, ev: "media_element_created",
                media_instance_id: instanceFor(element).id
            });
        });
        for (const ev of ["loadstart", "loadedmetadata", "canplay", "playing", "waiting",
                          "stalled", "pause", "ended", "error"]) {
            document.addEventListener(ev, event => {
                try {
                    const v = targetOf(event);
                    if (!event.isTrusted || !__isPrototypeOf(mediaPrototype, v)) return;
                    checkUrl();
                    const t = __elapsed();
                    const instance = instanceFor(v);
                    if (prototype && (ev === "loadstart" || ev === "loadedmetadata")) {
                        refreshBinding(v, ev);
                    }
                    const previous = ev === "loadstart" ? instance.session : null;
                    const last = instance.last;
                    let recreationReason = null;
                    if (ev === "loadstart") {
                        const current = __readGetter(currentSrc, v, "currentSrc");
                        const assigned = __readGetter(src, v, "src");
                        const source = instance.source;
                        const sourceCloseSeq = __traceWeakGet(sourceMeta, source)?.closeSeq ?? 0;
                        if (!previous) recreationReason = "initial_load";
                        else if (navSeq > previous.navSeq) recreationReason = "spa_transition";
                        else if (previous.errorCode !== null) recreationReason = "error_recovery";
                        else if (source === previous.source && sourceCloseSeq > previous.sourceCloseSeq) recreationReason = "source_closed";
                        else if (current !== previous.currentSrc || assigned !== previous.src) recreationReason = "src_changed";
                        else recreationReason = "media_reinitialized";
                        instance.session = {
                            id: "s" + ++nextSession, phase: previous ? "reused" : "initial",
                            navSeq, source, sourceCloseSeq, currentSrc: current, src: assigned, errorCode: null
                        };
                        lastSpaPlayback = instance;
                    } else if (ev === "loadedmetadata" && instance.session && !instance.session.source &&
                               (!instance.session.currentSrc || instance.session.currentSrc === __readGetter(currentSrc, v, "currentSrc")) &&
                               instance.session.src === __readGetter(src, v, "src")) {
                        instance.session.source = instance.source;
                    }
                    const session = instance.session;
                    // First seeing an element on "playing" does not establish when it loaded.
                    const freshSession = session && session.navSeq === navSeq &&
                        session.id !== lastTransition?.pre_transition_session_id;
                    let firstSinceTransition = null;
                    const stalePlaying = ev === "playing" && !!lastTransition && !freshSession;
                    if (ev === "playing" && freshSession) {
                        lastSpaPlayback = instance;
                        if (lastTransition?.awaiting_new_session) {
                            firstSinceTransition = __max(0, __round(t - lastTransition.t_ms));
                            lastTransition.first_playing_since_transition_ms = firstSinceTransition;
                            lastTransition.first_playing_session_id = session.id;
                            lastTransition.awaiting_new_session = false;
                        }
                    }
                    const buffered = __readGetter(mediaBuffered, v, "buffered");
                    const error = __readGetter(mediaErrorValue, v, "error");
                    const ready = __readGetter(mediaReady, v, "readyState");
                    const network = __readGetter(mediaNetwork, v, "networkState");
                    const errorCode = error ? __readGetter(mediaErrorCode, error, "code") ?? null : null;
                    if (errorCode !== null && instance.session) instance.session.errorCode = errorCode;
                    instance.last = { t, ready, network };
                    recordMedia({
                        kind: "media_element", tag: __readGetter(localName, v, "localName"), ev,
                        media_instance_id: instance.id, playback_session_id: instance.session?.id ?? null,
                        lifecycle_phase: instance.session?.phase ?? null,
                        recreation_reason: recreationReason,
                        spa_nav_seq: navSeq,
                        first_playing_since_transition_ms: firstSinceTransition,
                        ...(stalePlaying ? { stale_pre_transition_session:true } : {}),
                        state_diff: previous && last ? {
                            prev_session_id: previous.id, prev_ready_state: last.ready,
                            prev_network_state: last.network, prev_error_code: previous.errorCode,
                            elapsed_since_prev_ms: __round(t - last.t), spa_nav_seq: navSeq
                        } : null,
                        ready_state: ready, network_state: network,
                        current_time: finite(__readGetter(mediaTime, v, "currentTime")),
                        duration: finite(__readGetter(mediaDuration, v, "duration")),
                        buffered_end: bufferedEndOf(buffered),
                        error_code: errorCode,
                        error_message: mediaError(error && __readGetter(mediaErrorMessage, error, "message"))
                    });
                } catch {}
            }, { capture: true, passive: true });
        }

        const safeMime = value => {
            if (typeof value !== "string") return null;
            const mime = /^(?:(?:audio|video|application)\/[a-z0-9.+-]+)(?:;\s*codecs\s*=\s*"?[a-z0-9., -]+"?)?$/i;
            return __test(mime, value) && !__test(/[\r\n]/, value) ? __traceText(value, 80) : "[redacted]";
        };
        if (prototype) {
            const listen = EventTarget.prototype.addEventListener;
            const readyState = sourceReadyState;
            const bufferPrototype = window.SourceBuffer?.prototype;
            const buffered = bufferPrototype && __traceDescriptor(bufferPrototype, "buffered")?.get;
            const byteLengthGetters = __arrayFilter(__arrayFlatMap([ArrayBuffer.prototype, window.SharedArrayBuffer?.prototype,
                __getPrototype(Uint8Array.prototype), DataView.prototype], proto => proto ? [__traceDescriptor(proto, "byteLength")?.get] : []), Boolean);
            const mse = (source, op, fields = {}) => {
                let state = null;
                try { state = readyState ? apply(readyState, source, []) : null; } catch {}
                recordMedia({ kind:"mse", op, ...fields,
                    ...bindings(source), ready_state:state });
            };
            const bufferEvent = (buffer, op, fields = {}) => {
                const meta = __traceWeakGet(bufferMeta, buffer);
                mse(meta?.source, op, { mime:meta?.mime ?? null, ...fields });
            };
            const closeReason = (state, ended) => {
                if (state.endReason === "network") return "end_of_stream_network";
                if (state.endReason === "decode") return "end_of_stream_decode";
                if (state.endReason === null) return "end_of_stream_normal";
                if (state.bufferError) return "buffer_error";
                return ended ? "end_of_stream_normal" : "source_closed_without_end";
            };
            const watchSource = source => {
                const state = sourceState(source);
                if (state.watching) return state;
                state.watching = true;
                apply(listen, source, ["sourceopen", event => {
                    if (!event.isTrusted) return;
                    state.endReason = undefined;
                    state.ended = false;
                    state.bufferError = false;
                }, { passive:true }]);
                const events = ["sourceended", "sourceclose"];
                for (let i = 0; i < events.length; i++) {
                    const op = events[i];
                    apply(listen, source, [op, event => {
                        if (!event.isTrusted) return;
                        if (op === "sourceended") state.ended = true;
                        else state.closeSeq++;
                        try {
                            mse(source, op, { end_reason:state.endReason ?? null,
                                close_reason:closeReason(state, state.ended) });
                        } catch {}
                    }, { passive:true }]);
                }
                return state;
            };
            const failureFields = error => {
                let name;
                try { if (exceptionName) name = apply(exceptionName, error, []); } catch {}
                return { outcome_status:"threw", reason:name ?? null };
            };
            const recordFailure = op => (source, error) => {
                // Brand-check before allocating an ID for a failed call on an arbitrary receiver.
                try { if (readyState) apply(readyState, source, []); } catch { source = null; }
                if (source && isSource(source)) watchSource(source);
                mse(source, op, failureFields(error));
            };
            wrap(prototype, "addSourceBuffer", (source, args, buffer) => {
                const type = args[0];
                const state = watchSource(source);
                const mime = safeMime(type);
                __traceWeakSet(bufferMeta, buffer, { source, mime, id:"sb_" + ++nextBuffer, attached:true });
                apply(listen, buffer, ["error", event => {
                    if (!event.isTrusted) return;
                    state.bufferError = true;
                    try { mse(source, "buffer_error", { mime, close_reason:"buffer_error" }); } catch {}
                }, { passive:true }]);
                mse(source, "addSourceBuffer", { mime });
            }, recordFailure("addSourceBuffer"));
            wrap(prototype, "endOfStream", (source, args) => {
                const reason = args[0];
                const state = watchSource(source);
                state.closeSeq++;
                state.endReason = reason === "network" || reason === "decode" ? reason : null;
                mse(source, "endOfStream", { reason:state.endReason, end_reason:state.endReason,
                    close_reason:closeReason(state, true) });
            }, recordFailure("endOfStream"));
            wrap(bufferPrototype, "appendBuffer", (buffer, args) => {
                const data = args[0];
                let bufferedEnd = null;
                let byteLength = null;
                try {
                    const ranges = buffered ? apply(buffered, buffer, []) : null;
                    bufferedEnd = bufferedEndOf(ranges);
                } catch {}
                for (let i = 0; i < byteLengthGetters.length; i++) {
                    const get = byteLengthGetters[i];
                    try { byteLength = finite(apply(get, data, [])); break; } catch {}
                }
                bufferEvent(buffer, "appendBuffer", { byte_length:byteLength, buffered_end:bufferedEnd });
            }, (buffer, error) => bufferEvent(buffer, "appendBuffer", failureFields(error)));
            wrap(bufferPrototype, "abort", buffer => bufferEvent(buffer, "buffer_abort"),
                (buffer, error) => bufferEvent(buffer, "buffer_abort", failureFields(error)));
        }
    }

    if (location.hostname !== "www.youtube.com" && location.hostname !== "m.youtube.com") return;

    const ring = new __Array(200);
    let next = 0;
    let size = 0;
    let firstPlaying = null;
    let firstAdShowing = null;
    const snapshot = __snap;
    const elapsed = __elapsed;
    const timeOrigin = __origin;
    const record = event => {
        event.epoch_ms ??= __round(timeOrigin + elapsed());
        ring[next] = __traceFreeze(event);
        next = (next + 1) % ring.length;
        size = __min(size + 1, ring.length);
    };
    __traceDefine(window, "__zeusQaYtTimeline", {
        value: __traceFreeze({
            get startup() {
                return {first_playing_ms: firstPlaying, first_ad_showing_ms: firstAdShowing};
            },
            get events() {
                const oldest = (next + ring.length - size) % ring.length;
                return snapshot({ length: size }, (_, i) => ring[(oldest + i) % ring.length]);
            }
        })
    });

    const now = () => __round(elapsed());
    let player = null;
    let adShowing = false;
    let adInterrupting = false;
    const classList = __getter(window.Element?.prototype, "classList");
    const contains = window.DOMTokenList?.prototype.contains;
    const readAdState = () => {
        const tokens = __readGetter(classList, player, "classList");
        if (!tokens || !contains) return;
        const showing = apply(contains, tokens, ["ad-showing"]);
        const interrupting = apply(contains, tokens, ["ad-interrupting"]);
        if (showing === adShowing && interrupting === adInterrupting) return;
        adShowing = showing;
        adInterrupting = interrupting;
        if (showing && firstAdShowing === null) firstAdShowing = elapsed();
        record({
            kind: "ad_state", t_ms: now(),
            ad_showing: showing, ad_interrupting: interrupting
        });
    };
    const classes = new MutationObserver(readAdState);
    const disconnect = __uncurry(MutationObserver.prototype.disconnect);
    const observe = __uncurry(MutationObserver.prototype.observe);
    const playerById = document.getElementById.bind(document);
    const findPlayer = () => {
        const candidate = playerById("movie_player");
        if (!candidate) {
            if (player) {
                disconnect(classes);
                player = null;
            }
            return false;
        }
        disconnect(discovery);
        if (candidate !== player) {
            disconnect(classes);
            player = candidate;
            observe(classes, player, { attributes: true, attributeFilter: ["class"] });
            readAdState();
        }
        return true;
    };
    const discovery = new MutationObserver(findPlayer);
    const watchPlayer = () => {
        if (findPlayer()) return;
        // Home, feeds and results may never create a player. Recheck them on
        // navigation and video loadstart without watching their whole DOM.
        const path = location.pathname;
        if (path === "/watch" || __test(/^\/(?:live|shorts|clip|embed)\/[^/]+/, path)) {
            observe(discovery, document, { childList: true, subtree: true });
        } else {
            disconnect(discovery);
        }
    };
    watchPlayer();
    for (const ev of ["yt-navigate-start", "yt-navigate-finish"]) {
        window.addEventListener(ev, () => {
            // Keep route names only. Dynamic segments include Shorts, live and video IDs.
            const route = __split(location.pathname, "/", 2)[1];
            const path = location.pathname === "/" ? "/" :
                __test(/^(watch|shorts|live|clip|embed|feed|results|playlist)$/, route) ?
                    "/" + route : "/[redacted]";
            record({ kind: "nav_start_ms", t_ms: now(), ev, path });
            watchPlayer();
        }, { capture: true, passive: true });
    }
    const videoPrototype = window.HTMLVideoElement?.prototype;
    for (const ev of ["loadstart", "loadedmetadata", "loadeddata", "canplay",
                      "playing", "waiting", "stalled", "error"]) {
        document.addEventListener(ev, event => {
            const v = targetOf(event);
            if (!event.isTrusted || !videoPrototype || !__isPrototypeOf(videoPrototype, v)) return;
            if (ev === "playing" && firstPlaying === null) firstPlaying = elapsed();
            const currentTime = __readGetter(mediaTime, v, "currentTime");
            record({
                kind: "media_events", t_ms: now(), ev,
                rs: __readGetter(mediaReady, v, "readyState"),
                ns: __readGetter(mediaNetwork, v, "networkState"),
                ct: __finite(currentTime) ? __round(currentTime * 100) / 100 : null
            });
            if (ev === "loadstart") watchPlayer();
        }, { capture: true, passive: true });
    }
    try {
        const entriesOf = __uncurry(PerformanceObserverEntryList.prototype.getEntries);
        const resource = PerformanceResourceTiming.prototype;
        const entryName = __getter(resource, "name");
        const entryStart = __getter(resource, "startTime");
        const entryDuration = __getter(resource, "duration");
        const responseStatus = __getter(resource, "responseStatus");
        new PerformanceObserver(list => {
            const entries = entriesOf(list);
            for (let i = 0; i < entries.length; i++) {
                const e = entries[i];
                let endpoint;
                try {
                    endpoint = __exec(/\/youtubei\/v1\/(player|next)(?:\/|$)/, apply(__traceUrlPathname, new __traceUrlConstructor(apply(entryName, e, [])), []));
                } catch {
                    continue;
                }
                if (!endpoint) continue;
                const start = apply(entryStart, e, []);
                record({
                    kind: "player_api", t_ms: __round(start), epoch_ms: __round(timeOrigin + start),
                    dur_ms: __round(apply(entryDuration, e, [])),
                    path: "/youtubei/v1/" + endpoint[1],
                    status: responseStatus ? apply(responseStatus, e, []) : null
                });
            }
        }).observe({ type: "resource", buffered: true });
    } catch {}
})()"#;

const EXPRESSION: &str = r#"(() => {
    const timeOrigin = performance.timeOrigin;
    const sampled = performance.now();
    const finite = n => Number.isFinite(n) ? n : null;
    const rounded = n => Number.isFinite(n) && n >= 0 ? Math.round(n) : null;
    const ms = n => n > 0 ? rounded(n) : null;
    const nav = performance.getEntriesByType("navigation")[0];
    const media = [];
    const videos = document.getElementsByTagName("video");
    for (let i = 0; i < Math.min(videos.length, 4); i++) {
        const v = videos[i];
        const buffered = v.buffered;
        media.push({
            t_ms: Math.round(sampled), epoch_ms: Math.round(timeOrigin + sampled),
            ready_state: v.readyState,
            network_state: v.networkState,
            current_time: finite(v.currentTime),
            duration: finite(v.duration),
            paused: v.paused,
            ended: v.ended,
            playback_rate: finite(v.playbackRate),
            error_code: v.error?.code ?? null,
            buffered_end: buffered.length ? finite(buffered.end(buffered.length - 1)) : null
        });
    }
    let youtube = null;
    try {
        const p = playerById("movie_player");
        if (p) {
            let player_state = null;
            try {
                player_state = typeof p.getPlayerState === "function" ? finite(p.getPlayerState()) : null;
            } catch {}
            youtube = {
                ad_showing: p.classList.contains("ad-showing"),
                ad_interrupting: p.classList.contains("ad-interrupting"),
                player_state,
                zephium_marker: typeof navigator.userAgent === "string" && navigator.userAgent.includes("lactmilli")
            };
        }
    } catch {}
    let youtube_timeline = [];
    try {
        if (location.hostname === "www.youtube.com" || location.hostname === "m.youtube.com") {
            const events = window.__zeusQaYtTimeline?.events;
            if (Array.isArray(events)) youtube_timeline = events.slice(-160);
        }
    } catch {}
    const slow_resources = performance.getEntriesByType("resource").flatMap(entry => {
        try {
            const url = new URL(entry.name);
            if (url.protocol !== "https:" && url.protocol !== "http:") return [];
            return [{
                path: (url.origin + url.pathname).slice(0, 512),
                initiator: entry.initiatorType.slice(0, 32),
                t_ms: rounded(entry.responseEnd),
                epoch_ms: Math.round(timeOrigin + entry.responseEnd),
                duration_ms: rounded(entry.duration),
                transfer_size: finite(entry.transferSize),
                status: entry.responseStatus > 0 ? entry.responseStatus : null
            }];
        } catch {
            return [];
        }
    });
    const byDuration = (a, b) => b.duration_ms - a.duration_ms;
    const failed = entry => entry.status >= 400;
    return {
        page_epoch_ms: Date.now(),
        media_pipeline: {...window.__zeusQaMediaPipeline?.summary, dropped: window.__zeusQaMediaPipeline?.dropped,
            dropped_range: window.__zeusQaMediaPipeline?.dropped_range,
            buffer_appends_dropped: window.__zeusQaMediaPipeline?.buffer_appends_dropped,
            buffer_appends: window.__zeusQaMediaPipeline?.buffer_appends, append_summary: window.__zeusQaMediaPipeline?.append_summary},
        caller_stacks: window.__zeusQaCallerStacks?.snapshot().stacks,
        clock_origin_epoch_ms: Math.round(timeOrigin),
        epoch_ms: Math.round(timeOrigin + sampled),
        origin_path: (location.origin + location.pathname).slice(0, 512),
        title: document.title.slice(0, 120),
        navigation: {
            ttfb_ms: ms(nav?.responseStart),
            dom_interactive_ms: ms(nav?.domInteractive),
            dom_content_loaded_ms: ms(nav?.domContentLoadedEventEnd),
            load_event_ms: ms(nav?.loadEventEnd)
        },
        media,
        youtube,
        youtube_timeline,
        slow_resources: slow_resources
            .sort((a, b) => Number(failed(b)) - Number(failed(a)) || byDuration(a, b))
            .slice(0, 20)
            .sort(byDuration)
    };
})()"#;

// Rebuild a fixed shape before egress. The renderer reply is untrusted.
fn opt_u64(v: &Value, key: &str) -> Option<u64> {
    v.get(key).and_then(json_u64_ms)
}

fn opt_f64(v: &Value, key: &str) -> Option<f64> {
    v.get(key).and_then(Value::as_f64).filter(|n| n.is_finite())
}

pub(super) fn origin_path(value: &str) -> Option<String> {
    let url = url::Url::parse(value).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    let path = format!("{}{}", url.origin().ascii_serialization(), url.path());
    Some(path.chars().take(MAX_PATH_LENGTH).collect())
}

/// Strip URL path credentials used by common auth routes and matrix parameters.
pub(super) fn diagnostic_path(url: &url::Url) -> String {
    let mut private_tail = false;
    url.path()
        .split('/')
        .map(|part| {
            let part = part.split_once(';').map_or(part, |(head, _)| head);
            if private_tail {
                return "[redacted]";
            }
            private_tail = matches!(
                part.to_ascii_lowercase().as_str(),
                "token"
                    | "tokens"
                    | "access_token"
                    | "refresh_token"
                    | "id_token"
                    | "api-key"
                    | "apikey"
                    | "password"
                    | "reset-password"
                    | "authorization"
            );
            if part.starts_with("eyJ") && part.matches('.').count() >= 2 {
                "[redacted]"
            } else {
                part
            }
        })
        .collect::<Vec<_>>()
        .join("/")
        .chars()
        .take(MAX_PATH_LENGTH)
        .collect()
}

#[cfg(feature = "zeus-qa-trace")]
pub(crate) fn next_event_id() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    format!("ev{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

#[cfg(feature = "zeus-qa-trace")]
pub(crate) fn next_nav_id() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    format!("nav{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

pub(super) fn epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_millis() as u64)
}

#[cfg(feature = "zeus-qa-trace")]
pub(super) fn clock_skew_ms(page_epoch_ms: &Value) -> Option<i64> {
    let page_epoch_ms = i64::try_from(json_u64_ms(page_epoch_ms)?).ok()?;
    Some((epoch_ms() as i64).saturating_sub(page_epoch_ms))
}

pub(super) fn diagnostic_method(method: &str) -> Option<&'static str> {
    [
        "GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "OPTIONS", "CONNECT", "TRACE",
    ]
    .into_iter()
    .find(|standard| method.eq_ignore_ascii_case(standard))
}

/// Process-local correlation only. Neither the URL nor this key is emitted.
pub(super) fn diagnostic_request_key(url: &url::Url, method: &str) -> u64 {
    static HASHER: LazyLock<RandomState> = LazyLock::new(RandomState::new);
    let before_fragment = &url[..url::Position::AfterQuery];
    HASHER.hash_one((before_fragment, diagnostic_method(method)))
}

pub(super) fn classify_diagnostic_query(url: &url::Url) -> Value {
    use serde_json::Map;
    let mut class = Map::new();
    let mut signals = [false; 6];
    let mut mime_kind = None;
    for (key, value) in url.query_pairs() {
        match key.as_ref() {
            "oad" => signals[0] = true,
            "acont" if value == "1" => signals[1] = true,
            "ctier" if value == "L" => signals[2] = true,
            "mime" if mime_kind.is_none() => {
                mime_kind = if value.starts_with("video/") {
                    Some(("main_video", "video_mime_no_ad_signals"))
                } else if value.starts_with("audio/") {
                    Some(("main_audio", "audio_mime_no_ad_signals"))
                } else {
                    None
                };
            }
            "adformat" | "ad_type" => {
                signals[if key == "adformat" { 3 } else { 4 }] = true;
                class.insert(key.into_owned(), json!(true));
                continue;
            }
            "source" => {
                let source = value.to_ascii_lowercase();
                signals[5] |= source.contains("ad") || source.contains("promo");
            }
            _ => {}
        }
        if matches!(key.as_ref(), "cpn" | "oad") {
            if key == "cpn" {
                class.insert("cpn_present".into(), json!(true));
                continue;
            }
            // Presence is diagnostic even if the supplied value is invalid.
            class.entry("oad").or_insert(Value::Null);
        }
        if value.is_empty() || value.len() > 48 {
            continue;
        }
        // Use known labels and numeric grammars. An allowlisted key can still
        // carry arbitrary data, including a token, IP address, or cookie.
        let integer =
            |s: &str| !s.is_empty() && s.len() <= 18 && s.bytes().all(|b| b.is_ascii_digit());
        let valid = match key.as_ref() {
            "mime" => matches!(
                value.as_ref(),
                "video/mp4"
                    | "video/webm"
                    | "video/3gpp"
                    | "audio/mp4"
                    | "audio/webm"
                    | "audio/mpeg"
                    | "audio/aac"
                    | "audio/opus"
                    | "video/mpeg"
                    | "video/ogg"
                    | "audio/ogg"
                    | "audio/wav"
            ),
            "source" => matches!(
                value.as_ref(),
                "youtube"
                    | "yt_live_broadcast"
                    | "yt_otf"
                    | "yt_premiere"
                    | "yt_mirror"
                    | "yt_live"
            ),
            "c" => matches!(
                value.as_ref(),
                "WEB"
                    | "MWEB"
                    | "ANDROID"
                    | "IOS"
                    | "TVHTML5"
                    | "WEB_EMBEDDED_PLAYER"
                    | "WEB_REMIX"
                    | "TVHTML5_SIMPLY_EMBEDDED_PLAYER"
                    | "WEB_CREATOR"
                    | "WEB_KIDS"
                    | "ANDROID_VR"
            ),
            "ctier" => matches!(value.as_ref(), "A" | "H" | "L"),
            "dur" => value.split_once('.').map_or_else(
                || integer(&value),
                |(whole, fraction)| integer(whole) && integer(fraction),
            ),
            "range" => value
                .split_once('-')
                .is_some_and(|(from, to)| integer(from) && integer(to)),
            "itag" | "oad" | "acont" | "gir" | "clen" | "rn" | "rbuf" | "ump" | "srfvp" | "alr" => {
                integer(&value)
            }
            _ => false,
        };
        if valid {
            class
                .entry(key.into_owned())
                .and_modify(|slot| {
                    if slot.is_null() {
                        *slot = json!(&*value);
                    }
                })
                .or_insert_with(|| json!(&*value));
        }
    }
    let ad_signals: Vec<_> = [
        "oad",
        "acont=1",
        "ctier=L",
        "adformat",
        "ad_type",
        "source_ad",
    ]
    .into_iter()
    .zip(signals)
    .filter_map(|(name, matched)| matched.then_some(name))
    .collect();
    let (role, reason, status, confidence) = if !ad_signals.is_empty() {
        ("ad", "ad_query_signals", "confirmed", "high")
    } else if class.get("ump").and_then(Value::as_str) == Some("1") {
        (
            "ump_stream",
            "ump_multiplexed_without_ad_signals",
            "undetermined",
            "low",
        )
    } else if let Some((role, reason)) = mime_kind {
        (role, reason, "inferred", "medium")
    } else {
        ("unknown", "insufficient_signals", "undetermined", "low")
    };
    class.insert("classification_basis".into(), json!("url_query_heuristic"));
    class.insert("classification_status".into(), json!(status));
    class.insert("confidence".into(), json!(confidence));
    class.insert("media_role".into(), json!(role));
    class.insert("media_role_reason".into(), json!(reason));
    class.insert("ad_signals".into(), json!(ad_signals));
    Value::Object(class)
}

#[cfg(feature = "zeus-qa-trace")]
pub(super) fn classification_field<'a>(
    query: Option<&'a Value>,
    key: &str,
    fallback: &'static str,
) -> &'a str {
    query
        .and_then(|class| class[key].as_str())
        .unwrap_or(fallback)
}

fn scriptlet_secret_key(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("auth") || lower.contains("session") || scriptlet_sensitive_preview(text)
}

fn scriptlet_sensitive_preview(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    [
        "cookie",
        "token",
        "password",
        "passwd",
        "secret",
        "credential",
        "authorization",
        "bearer",
        "session_id",
        "session-id",
        "sessionid",
        "api_key",
        "api-key",
        "api key",
        "apikey",
        "sapisid",
        "hsid=",
        "ssid=",
        "://",
        "?",
        "#",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
        || ((lower.contains("auth") || lower.contains("session")) && text.contains(['=', ':']))
        || (lower.contains("eyj") && text.matches('.').count() >= 2)
}

fn scriptlet_preview(value: &Value) -> Option<String> {
    let text = value.as_str()?;
    if scriptlet_sensitive_preview(text) {
        return Some("[redacted]".into());
    }
    Some(
        text.chars()
            .take(120)
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect(),
    )
}

fn scriptlet_diff_summary(value: &Value, secret: bool) -> Option<Value> {
    let kind = value["type"].as_str()?;
    if !matches!(
        kind,
        "null"
            | "array"
            | "object"
            | "string"
            | "number"
            | "boolean"
            | "undefined"
            | "bigint"
            | "symbol"
            | "function"
            | "preview"
    ) {
        return None;
    }
    let mut summary = json!({"type":kind});
    if let Some(len) = value["len"].as_u64() {
        summary["len"] = json!(len);
    }
    let preview = if secret {
        Some("[redacted]".to_owned())
    } else {
        scriptlet_preview(&value["preview"]).map(|text| text.chars().take(80).collect())
    };
    if let Some(preview) = preview {
        summary["preview"] = json!(preview);
    }
    Some(summary)
}

fn scriptlet_diff_entry(item: &Value, secret_target: bool) -> Option<Value> {
    let raw_path = item["path"].as_str().filter(|path| !path.is_empty())?;
    let secret_path = scriptlet_secret_key(raw_path) || raw_path == "[redacted]";
    let path = if raw_path.contains(['?', '#'])
        || raw_path.contains("://")
        || (raw_path.to_ascii_lowercase().contains("eyj") && raw_path.matches('.').count() >= 2)
        || (secret_path && raw_path.contains(['=', ':']))
    {
        "[redacted]".to_owned()
    } else {
        raw_path
            .chars()
            .take(128)
            .map(|ch| if ch.is_control() { ' ' } else { ch })
            .collect()
    };
    let secret = secret_target || secret_path;
    let op = item["op"].as_str()?;
    let (before, after) = match op {
        "add" => (Value::Null, scriptlet_diff_summary(&item["after"], secret)?),
        "remove" => (
            scriptlet_diff_summary(&item["before"], secret)?,
            Value::Null,
        ),
        "replace" => (
            scriptlet_diff_summary(&item["before"], secret)?,
            scriptlet_diff_summary(&item["after"], secret)?,
        ),
        _ => return None,
    };
    Some(json!({"path":path,"op":op,"before":before,"after":after}))
}

fn scriptlet_url_hint(raw: &str) -> Option<String> {
    let url = url::Url::parse(raw).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    let hint = format!(
        "{}{}",
        url.origin().ascii_serialization(),
        diagnostic_path(&url)
    );
    // Avoid matching different long paths with a shared prefix.
    (hint.len() <= 160).then_some(hint)
}

fn sanitized_caller_origin(value: &Value, kind: &str) -> Option<String> {
    let origin = value.as_str()?;
    if kind == "zeus_scriptlet" {
        let authority = origin.strip_prefix("zeus-scriptlet://")?;
        return (origin.len() <= 160
            && !authority.is_empty()
            && authority.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'@' | b'-')
            }))
        .then(|| origin.to_owned());
    }
    let url = url::Url::parse(origin).ok()?;
    match (kind, url.scheme()) {
        ("same_origin_page" | "third_party_script", "http" | "https")
        | ("extension_or_internal", "chrome-extension" | "edge-extension") => {}
        _ => return None,
    }
    let host = url.host_str().filter(|host| {
        host.len() <= 253
            && host
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b".-:[]".contains(&byte))
    })?;
    let mut origin = format!("{}://{host}", url.scheme());
    if let Some(port) = url.port() {
        origin.push_str(&format!(":{port}"));
    }
    Some(origin)
}

fn sanitized_caller_path(value: &Value) -> Option<String> {
    let path = value.as_str()?.split(['?', '#']).next()?;
    if !path.starts_with('/')
        || path.starts_with("//")
        || path.contains('\\')
        || path.chars().any(char::is_control)
    {
        return None;
    }
    let url = url::Url::parse(&format!("https://example.invalid{path}")).ok()?;
    let path = diagnostic_path(&url);
    // Decode only for redaction checks. The exported pathname stays URL-encoded.
    let encoded = path
        .replace('+', "%2B")
        .replace('&', "%26")
        .replace('=', "%3D");
    let (decoded, _) = url::form_urlencoded::parse(encoded.as_bytes()).next()?;
    if decoded.contains(['@', '\\'])
        || decoded.chars().any(char::is_control)
        || scriptlet_sensitive_preview(&decoded)
    {
        return Some("/[redacted]".to_owned());
    }
    let mut path: String = path.chars().take(128).collect();
    if let Some(index) = path.rfind('%').filter(|index| path.len() - index < 3) {
        path.truncate(index);
    }
    Some(path)
}

fn sanitized_caller_frame(value: &Value) -> Option<Value> {
    let name = value["fn_name"].as_str()?;
    let leaf = name.rsplit('.').next()?;
    if ["__qa", "__trace", "__zt"]
        .iter()
        .any(|prefix| leaf.starts_with(prefix))
        || matches!(
            leaf,
            "__run" | "record" | "recordDiff" | "recordLongTimer" | "traceMutation"
        )
        || name.len() > 80
        || !(name == "<anonymous>"
            || name.split('.').all(|part| {
                let mut bytes = part.bytes();
                bytes
                    .next()
                    .is_some_and(|byte| byte.is_ascii_alphabetic() || matches!(byte, b'_' | b'$'))
                    && bytes.all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$'))
            }))
    {
        return None;
    }
    let name = if scriptlet_sensitive_preview(name) {
        "<anonymous>"
    } else {
        name
    };
    let kind = value["script_origin_kind"].as_str().filter(|kind| {
        matches!(
            *kind,
            "same_origin_page"
                | "third_party_script"
                | "injected_or_eval"
                | "extension_or_internal"
                | "zeus_scriptlet"
                | "unknown"
        )
    })?;
    let role = value["role"]
        .as_str()
        .filter(|role| matches!(*role, "subject" | "wrapper"))?;
    let origin = sanitized_caller_origin(&value["origin"], kind);
    let path = origin
        .as_ref()
        .and_then(|_| sanitized_caller_path(&value["path"]));
    Some(json!({
        "fn_name":name, "origin":origin, "path":path,
        "line":value["line"].as_u64().filter(|line| *line <= 999_999_999)?,
        "col":value["col"].as_u64().filter(|col| *col <= 999_999_999)?,
        "script_origin_kind":kind, "role":role
    }))
}

fn sanitized_caller_stack(value: &Value) -> Option<Vec<Value>> {
    let frames: Vec<_> = value
        .as_array()?
        .iter()
        .take(8)
        .filter_map(sanitized_caller_frame)
        .collect();
    (!frames.is_empty()).then_some(frames)
}

fn caller_stack_hash(value: &Value) -> Option<&str> {
    let id = value.as_str()?;
    let hex = id.strip_prefix("stk_")?;
    (hex.len() == 16 && hex.bytes().all(|byte| byte.is_ascii_hexdigit())).then_some(id)
}

fn sanitized_caller_stacks(value: &Value) -> Vec<Value> {
    let mut seen = std::collections::HashSet::new();
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let hash = caller_stack_hash(&entry["stack_hash"])?;
            let frames = sanitized_caller_stack(&entry["frames"])?;
            let frame_count = frames.len();
            if entry["frames"].as_array()?.len() != frame_count
                || entry["frame_count"].as_u64()? != frame_count as u64
                || !seen.insert(hash)
            {
                return None;
            }
            Some(json!({"stack_hash":hash, "frames":frames, "frame_count":frame_count}))
        })
        .collect()
}

fn preserve_caller_stack_hash(row: &mut Value, item: &Value) {
    if let Some(hash) = caller_stack_hash(&item["caller_stack_hash"]) {
        row["caller_stack_hash"] = json!(hash);
    }
}

pub(super) fn preserve_caller_stacks(result: &mut Value, raw: &Value) {
    if raw.get("caller_stacks_total").is_some() {
        result["caller_stacks_total"] = json!(raw["caller_stacks_total"].as_u64());
    }
    if raw["caller_stacks"].is_array() {
        result["caller_stacks"] = json!(sanitized_caller_stacks(&raw["caller_stacks"]));
    } else if raw.get("caller_stacks").is_some() {
        result["caller_stacks"] = Value::Null;
    }
}

fn sanitized_caller_attribution(item: &Value) -> (Option<Vec<Value>>, Option<Value>) {
    let stack = sanitized_caller_stack(&item["caller_stack"]);
    let primary = if let Some(frames) = &stack {
        frames
            .iter()
            .find(|frame| frame["role"] == "subject")
            .cloned()
    } else if caller_stack_hash(&item["caller_stack_hash"]).is_some() {
        item["primary_caller"].as_object().and_then(|fields| {
            let mut candidate = Value::Object(fields.clone());
            candidate["role"] = json!("subject");
            sanitized_caller_frame(&candidate)
        })
    } else {
        None
    }
    .and_then(|mut frame| {
        frame.as_object_mut()?.remove("role");
        Some(frame)
    });
    (stack, primary)
}

fn scriptlet_request_method(value: &Value) -> Option<String> {
    let method = value.as_str()?;
    ((1..=16).contains(&method.len())
        && method
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"!#$%&'*+.^_\x60|~-".contains(&byte)))
    .then(|| method.to_ascii_uppercase())
}

fn scriptlet_request_id(value: &Value) -> Option<&str> {
    value.as_str().filter(|id| {
        (1..=128).contains(&id.len())
            && id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b".-_:".contains(&byte))
            && !scriptlet_sensitive_preview(id)
    })
}

pub fn scriptlet_trace_event(item: &Value) -> Option<Value> {
    let scriptlet: String = scriptlet_preview(&item["scriptlet"])?
        .chars()
        .take(64)
        .collect();
    let phase = match item.get("phase")?.as_str()? {
        p @ ("registered" | "invoked" | "injected" | "started" | "applied" | "skipped"
        | "error" | "mutation" | "state_change" | "hook_installed" | "handler_executed") => p,
        _ => return None,
    };
    let t_ms = opt_u64(item, "t_ms");
    let epoch_ms = opt_u64(item, "epoch_ms");
    let target = scriptlet_preview(&item["target"]).map(|s| s.chars().take(96).collect::<String>());
    let op = scriptlet_preview(&item["op"]).map(|s| s.chars().take(32).collect::<String>());
    let reason = scriptlet_preview(&item["reason"]);
    let fields: Option<Vec<String>> = item.get("fields").and_then(Value::as_array).map(|arr| {
        arr.iter()
            .take(12)
            .filter_map(|v| scriptlet_preview(v).map(|s| s.chars().take(48).collect()))
            .collect()
    });
    let previews = item["before_preview"]
        .as_str()
        .zip(item["after_preview"].as_str());
    let status = match item["status"].as_str() {
        Some(
            status @ ("registered" | "not_executed" | "applied" | "no_change" | "failed"
            | "skipped" | "unknown" | "installed" | "partial"),
        ) => status,
        _ => match phase {
            "registered" => "registered",
            "hook_installed" => "installed",
            "error" => "failed",
            "skipped" => "skipped",
            "invoked" | "handler_executed"
                if item["changed_count"].as_u64().is_some_and(|n| n > 0) =>
            {
                "applied"
            }
            "applied" if previews.is_some() => "applied",
            "mutation" | "state_change" => match previews {
                Some(("[redacted]", _)) | Some((_, "[redacted]")) | None => "unknown",
                Some((before, after)) if before == after => "no_change",
                Some(_) => "applied",
            },
            _ => "unknown",
        },
    };
    let certainty_from_status = match status {
        "partial" | "unknown" => status,
        _ => "observed",
    };
    let observation_certainty = item["observation_certainty"]
        .as_str()
        .filter(|certainty| *certainty == certainty_from_status)
        .unwrap_or(certainty_from_status);
    let secret_target = target.as_deref() == Some("[redacted]")
        || item["target"].as_str().is_some_and(scriptlet_secret_key);
    let raw_diff = item["diff"].as_array();
    let diff: Option<Vec<Value>> = raw_diff.map(|rows| {
        rows.iter()
            .take(24)
            .filter_map(|row| scriptlet_diff_entry(row, secret_target))
            .collect()
    });
    let diff_truncated = item["diff_truncated"] == true
        || raw_diff
            .zip(diff.as_ref())
            .is_some_and(|(raw, diff)| raw.len() > diff.len());
    let request_url_hint = item["request_url_hint"]
        .as_str()
        .and_then(scriptlet_url_hint);
    let integer = |key: &str, min| {
        item[key]
            .as_u64()
            .filter(|&value| (min..=(1_u64 << 53) - 1).contains(&value))
    };
    let repeat_count = integer("repeat_count", 1);
    let repeat_span = integer("first_epoch_ms", 0)
        .zip(integer("last_epoch_ms", 0))
        .filter(|(first, last)| first <= last && repeat_count.is_some());
    let aggregated = repeat_count.is_some_and(|count| count > 1);
    let request_id = (!aggregated)
        .then(|| scriptlet_request_id(&item["request_id"]))
        .flatten();
    let correlation_status = if aggregated {
        "aggregated"
    } else if request_id.is_some() {
        "explicit"
    } else if request_url_hint.is_some() {
        "unmatched"
    } else {
        "not_applicable"
    };
    let preview = |key: &str| {
        if secret_target && item[key].is_string() {
            Some("[redacted]".to_owned())
        } else {
            scriptlet_preview(&item[key])
        }
    };
    let context_kind = match item["context_kind"].as_str() {
        Some(kind @ ("top_frame" | "subframe")) => kind,
        _ => "unknown",
    };
    let (caller_stack, primary_caller) = sanitized_caller_attribution(item);
    let caller_source = match item["caller_source"].as_str() {
        Some(source @ ("page_or_scriptlet" | "observer_filtered_out")) => source,
        _ => "unknown",
    };
    let observation_scope = match item["observation_scope"].as_str() {
        Some(
            scope @ ("argument" | "target_object" | "return_value" | "async_return_value"
            | "multiple" | "unobservable"),
        ) => Some(scope),
        _ => None,
    };
    let mut event = json!({
        "epoch_ms": epoch_ms,
        "t_ms": t_ms,
        "scriptlet": scriptlet,
        "phase": phase,
        "execution_order": integer("execution_order", 1),
        "context_kind": context_kind,
        "rule_version": integer("rule_version", 1),
        "started_epoch_ms": opt_u64(item, "started_epoch_ms"),
        "finished_epoch_ms": opt_u64(item, "finished_epoch_ms"),
        "duration_ms": opt_u64(item, "duration_ms"),
        "target": target,
        "op": op,
        "fields": fields,
        "reason": reason,
        "before_preview": preview("before_preview"),
        "after_preview": preview("after_preview"),
        "caller": (caller_source != "observer_filtered_out").then(|| scriptlet_preview(&item["caller"])).flatten(),
        "caller_source": caller_source,
        "caller_stack": caller_stack,
        "primary_caller": primary_caller,
        "status": status,
        "observation_scope": observation_scope,
        "observability_reason": scriptlet_preview(&item["observability_reason"]),
        "observation_certainty": observation_certainty,
        "arg_changed": item["arg_changed"].as_bool(),
        "target_changed": item["target_changed"].as_bool(),
        "return_changed": item["return_changed"].as_bool(),
        "repeat_count": repeat_count,
        "first_epoch_ms": repeat_span.map(|(first, _)| first),
        "last_epoch_ms": repeat_span.map(|(_, last)| last),
        "diff": diff,
        "diff_truncated": diff_truncated,
        "changed_count": item["changed_count"].as_u64(),
        "request_url_hint": request_url_hint,
        "request_method": scriptlet_request_method(&item["request_method"]),
        "request_id": request_id,
        "correlation_status": correlation_status,
        "candidate_request_ids": Value::Null,
    });
    preserve_caller_stack_hash(&mut event, item);
    #[cfg(feature = "zeus-qa-trace")]
    if !aggregated {
        add_async_context(item, &mut event);
    }
    Some(event)
}

pub fn correlate_scriptlet_trace_with_network(events: &mut [Value], network_responses: &[Value]) {
    let responses: Vec<_> = network_responses
        .iter()
        .filter_map(|row| {
            let id = scriptlet_request_id(&row["request_id"])?;
            let url = row["origin"]
                .as_str()
                .zip(row["path"].as_str())
                .filter(|(_, path)| path.starts_with('/'))
                .and_then(|(origin, path)| scriptlet_url_hint(&format!("{origin}{path}")))
                .or_else(|| row["url"].as_str().and_then(scriptlet_url_hint))?;
            let method = scriptlet_request_method(&row["method"]);
            let epoch = opt_u64(row, "epoch_ms");
            let start = opt_u64(row, "started_epoch_ms");
            let end =
                opt_u64(row, "finished_epoch_ms").or_else(|| opt_u64(row, "response_epoch_ms"));
            Some((id, url, method, epoch, start.zip(end)))
        })
        .collect();
    for event in events.iter_mut().filter(|event| event.is_object()) {
        event["candidate_request_ids"] = Value::Null;
        if event["repeat_count"]
            .as_u64()
            .is_some_and(|count| count > 1)
        {
            event["request_id"] = Value::Null;
            event["correlation_status"] = json!("aggregated");
            continue;
        }
        if scriptlet_request_id(&event["request_id"]).is_some() {
            event["correlation_status"] = json!("explicit");
            continue;
        }
        event["request_id"] = Value::Null;
        let Some(hint) = event["request_url_hint"]
            .as_str()
            .and_then(scriptlet_url_hint)
        else {
            event["correlation_status"] = json!("not_applicable");
            continue;
        };
        event["correlation_status"] = json!("unmatched");
        let Some(time) = opt_u64(event, "epoch_ms") else {
            continue;
        };
        let method = scriptlet_request_method(&event["request_method"]);
        let mut matches: Vec<_> = responses
            .iter()
            .filter_map(|(id, url, row_method, epoch, phase)| {
                if *url != hint || (method.is_some() && *row_method != method) {
                    return None;
                }
                let closest = match *phase {
                    Some((start, end))
                        if start <= end
                            && (start.saturating_sub(500)..=end.saturating_add(2000))
                                .contains(&time) =>
                    {
                        end
                    }
                    Some(_) => return None,
                    None => epoch.filter(|epoch| time.abs_diff(*epoch) <= 2000)?,
                };
                Some((*id, time.abs_diff(closest)))
            })
            .collect();
        match matches.as_mut_slice() {
            [] => {}
            [(id, _)] => {
                event["request_id"] = json!(id);
                event["correlation_status"] = json!("matched_unique");
            }
            matches => {
                matches.sort_unstable_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(b.0)));
                let mut candidates = Vec::new();
                for (id, _) in matches {
                    if !candidates.contains(id) {
                        candidates.push(*id);
                    }
                    if candidates.len() == 6 {
                        break;
                    }
                }
                event["correlation_status"] = json!("ambiguous");
                event["candidate_request_ids"] = json!(candidates);
            }
        }
    }
}

fn media_error_message(value: &Value) -> Option<String> {
    let message = value.as_str().filter(|message| !message.is_empty())?;
    let category = message.split([':', ' ']).next()?;
    let known_category = [
        "PIPELINE_ERROR_",
        "DEMUXER_ERROR_",
        "DECODER_ERROR_",
        "MEDIA_ERR_",
    ]
    .iter()
    .any(|prefix| {
        category.strip_prefix(prefix).is_some_and(|suffix| {
            (1..=60).contains(&suffix.len())
                && suffix
                    .bytes()
                    .all(|ch| ch.is_ascii_uppercase() || ch == b'_')
        })
    });
    Some(if !known_category {
        "[redacted]".into()
    } else if message == category {
        category.into()
    } else {
        format!("{category}: [redacted]")
    })
}

fn media_mime(value: &Value) -> Option<String> {
    let mime = value.as_str()?;
    let lower = mime.to_ascii_lowercase();
    let (kind, parameters) = lower
        .split_once(';')
        .map_or((lower.as_str(), None), |(kind, params)| {
            (kind, Some(params.trim()))
        });
    let valid_kind = kind.split_once('/').is_some_and(|(family, subtype)| {
        matches!(family, "audio" | "video" | "application")
            && !subtype.is_empty()
            && subtype
                .bytes()
                .all(|ch| ch.is_ascii_alphanumeric() || b".+-".contains(&ch))
    });
    let valid_parameters = parameters.is_none_or(|params| {
        params.split_once('=').is_some_and(|(key, codecs)| {
            key.trim() == "codecs"
                && codecs
                    .trim()
                    .trim_matches('"')
                    .bytes()
                    .all(|ch| ch.is_ascii_alphanumeric() || b"., -".contains(&ch))
        })
    });
    if !valid_kind || !valid_parameters {
        return Some("[redacted]".into());
    }
    scriptlet_preview(value).map(|text| text.chars().take(80).collect())
}

fn telemetry_id<'a>(value: &'a Value, prefix: &str) -> Option<&'a str> {
    let id = value.as_str()?;
    let suffix = id.strip_prefix(prefix)?;
    (!suffix.is_empty() && suffix.len() <= 40 && suffix.bytes().all(|byte| byte.is_ascii_digit()))
        .then_some(id)
}

#[cfg(feature = "zeus-qa-trace")]
pub(super) fn page_session_id(value: &Value) -> Option<&str> {
    let id = value.as_str()?;
    let (epoch, nonce) = id.strip_prefix("pg_")?.split_once('_')?;
    (epoch.parse::<u64>().is_ok()
        && !nonce.is_empty()
        && nonce.len() <= 16
        && nonce
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit()))
    .then_some(id)
}

#[cfg(feature = "zeus-qa-trace")]
pub(super) fn navigation_transitions(raw: &Value) -> Vec<Value> {
    let Some(events) = raw["events"].as_array() else {
        return Vec::new();
    };
    events[events.len().saturating_sub(60)..].iter().filter_map(|item| {
        let trigger = item["trigger"].as_str()?;
        if !matches!(trigger,
            "pushState" | "replaceState" | "popstate" | "hashchange" | "navigation_api" | "url_change"
        ) {
            return None;
        }
        let from_path = diagnostic_origin_path(item["from_path"].as_str()?)?;
        let to_path = diagnostic_origin_path(item["to_path"].as_str()?)?;
        let previous_session = telemetry_id(&item["pre_transition_session_id"], "s");
        let first_playing_session = telemetry_id(&item["first_playing_session_id"], "s")
            .filter(|session| Some(*session) != previous_session && item["awaiting_new_session"] == false);
        Some(json!({
            "seq": item["seq"].as_u64().filter(|seq| *seq > 0)?,
            "navigation_kind":"spa_transition","trigger":trigger,
            "query_changed": from_path == to_path && item["query_changed"] == true,
            "from_path":from_path, "to_path":to_path,
            "epoch_ms":opt_u64(item,"epoch_ms")?,
            "t_ms":opt_u64(item,"t_ms")?,
            "pre_transition_session_id":previous_session,
            "awaiting_new_session":item["awaiting_new_session"].as_bool(),
            "first_playing_session_id":first_playing_session,
            "first_playing_since_transition_ms":opt_u64(item,"first_playing_since_transition_ms").filter(|_| first_playing_session.is_some())
        }))
    }).collect()
}

pub(super) fn diagnostic_origin_path(value: &str) -> Option<String> {
    let url = url::Url::parse(value).ok()?;
    matches!(url.scheme(), "http" | "https").then(|| {
        format!(
            "{}{}",
            url.origin().ascii_serialization(),
            diagnostic_path(&url)
        )
        .chars()
        .take(MAX_PATH_LENGTH)
        .collect::<String>()
    })
}

#[cfg(feature = "zeus-qa-trace")]
fn media_lifecycle_state(raw: &Value) -> Option<Value> {
    raw.as_object()?;
    Some(json!({
        "has_src":raw["has_src"].as_bool(),
        "src_kind":raw["src_kind"].as_str().filter(|kind| matches!(*kind, "blob" | "http" | "other" | "none")),
        "has_src_object":raw["has_src_object"].as_bool(),
        "media_source_id":telemetry_id(&raw["media_source_id"], "ms_"),
        "ready_state":opt_u64(raw,"ready_state").filter(|state| *state <= 4),
        "network_state":opt_u64(raw,"network_state").filter(|state| *state <= 3),
        "paused":raw["paused"].as_bool(),
        "current_time_ms":opt_f64(raw,"current_time_ms"),
        "playback_session_id":telemetry_id(&raw["playback_session_id"], "s")
    }))
}

#[cfg(feature = "zeus-qa-trace")]
fn media_lifecycle_caller(raw: &Value) -> Option<String> {
    let mut parts = raw.as_str()?.rsplitn(3, ':');
    let column = parts.next()?;
    let line = parts.next()?;
    let name = parts.next()?;
    let coordinate = |part: &str| {
        !part.is_empty() && part.len() <= 9 && part.bytes().all(|byte| byte.is_ascii_digit())
    };
    if name.len() > 80
        || !coordinate(line)
        || !coordinate(column)
        || !(name == "<anonymous>"
            || (name
                .bytes()
                .next()
                .is_some_and(|byte| byte.is_ascii_alphabetic() || matches!(byte, b'_' | b'$'))
                && name.bytes().all(|byte| {
                    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$' | b'.' | b'<' | b'>')
                })))
    {
        return None;
    }
    scriptlet_preview(raw).filter(|caller| caller != "[redacted]")
}

#[cfg(feature = "zeus-qa-trace")]
fn media_lifecycle_event(item: &Value, t_ms: u64, epoch_ms: u64) -> Option<Value> {
    let op = item["op"].as_str().filter(|op| {
        matches!(
            *op,
            "attach_src"
                | "detach_src"
                | "reinit_src"
                | "attach_src_object"
                | "detach_src_object"
                | "reinit_src_object"
                | "load_reinit"
                | "revoke_object_url"
                | "remove_source_buffer"
        )
    })?;
    let status = item["status"]
        .as_str()
        .filter(|status| matches!(*status, "ok" | "failed"))?;
    let (certainty, basis) = match (
        (if item["causal_certainty"] == "direct" {
            &item["binding_causal_certainty"]
        } else {
            &item["causal_certainty"]
        })
        .as_str(),
        item["causal_basis"].as_str(),
    ) {
        (
            Some("confirmed"),
            Some(
                basis @ ("direct_api_call" | "src_object_binding" | "object_url_binding"
                | "buffer_membership"),
            ),
        ) => ("confirmed", Some(basis)),
        (Some("inferred"), Some("retained_object_url_binding")) => {
            ("inferred", Some("retained_object_url_binding"))
        }
        (Some("unknown"), Some("untracked_src_url")) => ("unknown", Some("untracked_src_url")),
        _ => ("unknown", None),
    };
    let before = media_lifecycle_state(&item["before_state"]);
    let after = media_lifecycle_state(&item["after_state"]);
    let state_diff: Map<String, Value> = before
        .as_ref()
        .and_then(Value::as_object)
        .zip(after.as_ref().and_then(Value::as_object))
        .into_iter()
        .flat_map(|(before, after)| {
            after
                .iter()
                .filter(|(key, value)| before.get(*key) != Some(*value))
                .map(|(key, value)| (key.clone(), value.clone()))
        })
        .collect();
    let caller = (item["caller_source"] == "page_or_scriptlet")
        .then(|| media_lifecycle_caller(&item["caller"]))
        .flatten();
    let caller_source = if caller.is_some() {
        "page_or_scriptlet"
    } else if item["caller_source"] == "observer_filtered_out" {
        "observer_filtered_out"
    } else {
        "unknown"
    };
    let (caller_stack, primary_caller) = sanitized_caller_attribution(item);
    let mut event = json!({
        "kind":"media_lifecycle","op":op,"t_ms":t_ms,"epoch_ms":epoch_ms,"status":status,
        "media_instance_id":telemetry_id(&item["media_instance_id"], "m"),
        "media_source_id":telemetry_id(&item["media_source_id"], "ms_"),
        "previous_media_source_id":telemetry_id(&item["previous_media_source_id"], "ms_"),
        "playback_session_id":telemetry_id(&item["playback_session_id"], "s"),
        "previous_session_id":telemetry_id(&item["previous_session_id"], "s"),
        "before_state":before,"after_state":after,"state_diff":state_diff,
        "causal_certainty":certainty,"causal_basis":basis,"caller":caller,"caller_source":caller_source,
        "caller_stack":caller_stack,"primary_caller":primary_caller
    });
    preserve_caller_stack_hash(&mut event, item);
    if op == "remove_source_buffer" {
        event["source_buffer_id"] = json!(telemetry_id(&item["source_buffer_id"], "sb_"));
    }
    if status == "failed" {
        event["error_name"] = json!(item["error_name"]
            .as_str()
            .filter(|name| matches!(
                *name,
                "InvalidStateError"
                    | "NotFoundError"
                    | "NotSupportedError"
                    | "InvalidAccessError"
                    | "QuotaExceededError"
                    | "SecurityError"
                    | "AbortError"
                    | "TypeError"
                    | "Error"
                    | "UnknownError"
            ))
            .unwrap_or("UnknownError"));
    }
    add_async_context(item, &mut event);
    if event["causal_certainty"] == "direct" {
        event["binding_causal_certainty"] = json!(certainty);
    }
    Some(event)
}

fn media_pipeline_event(item: &Value) -> Option<Value> {
    let t_ms = opt_u64(item, "t_ms")?;
    let epoch_ms = opt_u64(item, "epoch_ms")?;
    let kind = item["kind"].as_str()?;
    match kind {
        #[cfg(feature = "zeus-qa-trace")]
        "media_lifecycle" => media_lifecycle_event(item, t_ms, epoch_ms),
        "media_element" => {
            let tag = item["tag"].as_str()?;
            let ev = item["ev"].as_str()?;
            if !matches!(tag, "video" | "audio")
                || !matches!(
                    ev,
                    "media_element_created"
                        | "loadstart"
                        | "loadedmetadata"
                        | "canplay"
                        | "playing"
                        | "waiting"
                        | "stalled"
                        | "pause"
                        | "ended"
                        | "error"
                )
            {
                return None;
            }
            let diff = &item["state_diff"];
            let state_diff = telemetry_id(&diff["prev_session_id"], "s").map(|session| json!({
                "prev_session_id":session,
                "prev_ready_state":opt_u64(diff,"prev_ready_state").filter(|state| *state <= 4),
                "prev_network_state":opt_u64(diff,"prev_network_state").filter(|state| *state <= 3),
                "prev_error_code":opt_u64(diff,"prev_error_code").filter(|code| (1..=4).contains(code)),
                "elapsed_since_prev_ms":opt_u64(diff,"elapsed_since_prev_ms"),
                "spa_nav_seq":opt_u64(diff,"spa_nav_seq")
            }));
            let mut event = json!({
                "kind":kind,"t_ms":t_ms,"epoch_ms":epoch_ms,"tag":tag,"ev":ev,
                "media_instance_id":telemetry_id(&item["media_instance_id"], "m"),
                "playback_session_id":telemetry_id(&item["playback_session_id"], "s"),
                "lifecycle_phase":item["lifecycle_phase"].as_str().filter(|v| matches!(*v, "initial" | "reused")),
                "state_diff":state_diff,"spa_nav_seq":opt_u64(item,"spa_nav_seq"),
                "first_playing_since_transition_ms":opt_u64(item,"first_playing_since_transition_ms")
                    .filter(|_| ev == "playing" && item["stale_pre_transition_session"] != true),
                "ready_state":opt_u64(item,"ready_state").filter(|state| *state <= 4),
                "network_state":opt_u64(item,"network_state").filter(|state| *state <= 3),
                "current_time":opt_f64(item,"current_time"),"duration":opt_f64(item,"duration"),
                "buffered_end":opt_f64(item,"buffered_end"),
                "error_code":opt_u64(item,"error_code").filter(|code| (1..=4).contains(code)),
                "error_message":media_error_message(&item["error_message"])
            });
            if ev == "playing" && item["stale_pre_transition_session"] == true {
                event["stale_pre_transition_session"] = json!(true);
            }
            if ev == "loadstart" {
                event["recreation_reason"] =
                    json!(item["recreation_reason"].as_str().filter(|reason| matches!(
                        *reason,
                        "initial_load"
                            | "spa_transition"
                            | "error_recovery"
                            | "source_closed"
                            | "src_changed"
                            | "media_reinitialized"
                    )));
            }
            Some(event)
        }
        "mse" => {
            let op = item["op"].as_str()?;
            if !matches!(
                op,
                "addSourceBuffer"
                    | "endOfStream"
                    | "sourceended"
                    | "sourceclose"
                    | "buffer_error"
                    | "appendBuffer"
                    | "buffer_abort"
            ) {
                return None;
            }
            let mut event = json!({
                "kind":kind,"t_ms":t_ms,"epoch_ms":epoch_ms,"op":op,
                "mime":media_mime(&item["mime"]),
                "outcome_status":item["outcome_status"].as_str().filter(|status| *status == "threw"),
                "reason":item["reason"].as_str().filter(|reason| matches!(*reason,
                    "network" | "decode" | "InvalidAccessError" | "InvalidStateError" |
                    "NotSupportedError" | "QuotaExceededError" | "TypeError")),
                "ready_state":item["ready_state"].as_str().filter(|state| matches!(*state, "closed" | "open" | "ended"))
            });
            event.as_object_mut()?.extend(media_ownership(item));
            #[cfg(feature = "zeus-qa-trace")]
            add_async_context(item, &mut event);
            if op == "appendBuffer" {
                event["byte_length"] =
                    json!(opt_u64(item, "byte_length").filter(|n| *n < (1 << 53)));
                event["buffered_end"] = json!(opt_f64(item, "buffered_end").filter(|t| *t >= 0.0));
            }
            if matches!(
                op,
                "endOfStream" | "sourceended" | "sourceclose" | "buffer_error"
            ) {
                event["end_reason"] = json!(item["end_reason"]
                    .as_str()
                    .filter(|reason| matches!(*reason, "network" | "decode")));
                event["close_reason"] =
                    json!(item["close_reason"].as_str().filter(|reason| matches!(
                        *reason,
                        "end_of_stream_network"
                            | "end_of_stream_decode"
                            | "end_of_stream_normal"
                            | "source_closed_without_end"
                            | "buffer_error"
                    )));
            }
            Some(event)
        }
        _ => None,
    }
}

fn media_ownership(item: &Value) -> Map<String, Value> {
    let source = telemetry_id(&item["media_source_id"], "ms_");
    let media = telemetry_id(&item["media_instance_id"], "m");
    let ownership = item["ownership_status"].as_str().filter(|status| {
        source.is_some() && media.is_some() && matches!(*status, "confirmed" | "inferred")
    });
    Map::from_iter([
        ("media_source_id".into(), json!(source)),
        (
            "ownership_status".into(),
            json!(ownership.unwrap_or("unknown")),
        ),
        (
            "media_instance_id".into(),
            json!(media.filter(|_| ownership.is_some())),
        ),
        (
            "session_id".into(),
            json!(telemetry_id(&item["session_id"], "s").filter(|_| ownership.is_some())),
        ),
    ])
}

fn recent_rows(
    raw: &Value,
    cap: usize,
    window_ms: Option<(f64, f64)>,
) -> impl Iterator<Item = &Value> {
    let rows = raw.as_array().map_or(&[][..], Vec::as_slice);
    rows[rows.len().saturating_sub(cap)..]
        .iter()
        .filter(move |item| {
            window_ms.is_none_or(|(since, cutoff)| {
                opt_u64(item, "t_ms")
                    .is_some_and(|t| (since.round()..=cutoff.round()).contains(&(t as f64)))
            })
        })
}

fn append_summary(raw: &Value) -> Value {
    let by_mime: serde_json::Map<_, _> = raw["by_mime"]
        .as_object()
        .into_iter()
        .flatten()
        .take(16)
        .filter_map(|(key, counts)| {
            let mime = if matches!(key.as_str(), "unknown" | "other") {
                key.clone()
            } else {
                media_mime(&json!(key))?
            };
            Some((
                mime,
                json!({"count":opt_u64(counts, "count")?, "bytes":opt_u64(counts, "bytes")?}),
            ))
        })
        .collect();
    json!({
        "total_count":opt_u64(raw, "total_count").unwrap_or(0),
        "total_bytes":opt_u64(raw, "total_bytes").unwrap_or(0),
        "first_append_epoch_ms":opt_u64(raw, "first_append_epoch_ms"),
        "last_append_epoch_ms":opt_u64(raw, "last_append_epoch_ms"),
        "by_mime":by_mime
    })
}

fn sanitized_dropped_range(raw: &Value) -> Option<Value> {
    let from = opt_u64(raw, "from_epoch_ms")?;
    let to = opt_u64(raw, "to_epoch_ms")?;
    (from <= to).then(|| json!({"from_epoch_ms":from, "to_epoch_ms":to}))
}

pub(super) fn scriptlet_trace_dropped_range(raw: &Value, dropped: u64) -> Value {
    if dropped == 0 {
        return Value::Null;
    }
    sanitized_dropped_range(raw).unwrap_or(Value::Null)
}

pub(super) fn scriptlet_observer_overhead(raw: &Value) -> Option<Value> {
    let counter = |key: &str| raw[key].as_u64().filter(|&n| n < (1_u64 << 53));
    let duration = |key: &str| raw[key].as_f64().filter(|&n| n.is_finite() && n >= 0.0);
    let record_calls = counter("record_calls")?;
    let diff_calls = counter("diff_calls")?;
    let wrapper_calls = counter("wrapper_calls")?;
    let snapshot_calls = counter("snapshot_calls")?;
    let aggregated_hits = counter("aggregated_hits")?;
    let total_ms = duration("total_ms")?;
    let max_call_ms = duration("max_call_ms")?;
    let record_ms = duration("record_ms")?;
    let diff_ms = duration("diff_ms")?;
    let wrapper_ms = duration("wrapper_ms")?;
    let snapshot_ms = duration("snapshot_ms")?;
    let breakdown_ms = record_ms + diff_ms + wrapper_ms + snapshot_ms;
    // Each bucket and the longest call accumulate intervals in a different order.
    let tolerance = total_ms.max(1.0) * 1e-9;
    if !breakdown_ms.is_finite()
        || (breakdown_ms - total_ms).abs() > tolerance
        || aggregated_hits > record_calls
        || max_call_ms - total_ms > tolerance
    {
        return None;
    }
    Some(json!({
        "record_calls": record_calls,
        "diff_calls": diff_calls,
        "wrapper_calls": wrapper_calls,
        "snapshot_calls": snapshot_calls,
        "aggregated_hits": aggregated_hits,
        "total_ms": total_ms,
        "max_call_ms": max_call_ms,
        "record_ms": record_ms,
        "diff_ms": diff_ms,
        "wrapper_ms": wrapper_ms,
        "snapshot_ms": snapshot_ms,
    }))
}

pub(super) fn include_dropped_epoch(range: &mut Value, epoch: u64) {
    let from = opt_u64(range, "from_epoch_ms").map_or(epoch, |from| from.min(epoch));
    let to = opt_u64(range, "to_epoch_ms").map_or(epoch, |to| to.max(epoch));
    *range = json!({"from_epoch_ms":from, "to_epoch_ms":to});
}

pub(super) fn event_loss(
    raw: &Value,
    projection_drops: u64,
    fields: &[&str],
) -> serde_json::Map<String, Value> {
    let omitted_fields: std::collections::BTreeSet<_> = fields
        .iter()
        .copied()
        .filter(|field| {
            raw["omitted_fields"]
                .as_array()
                .is_some_and(|values| values.iter().any(|value| value == *field))
        })
        .collect();
    let dropped_events_count = raw["dropped_events_count"]
        .as_u64()
        .map(|count| count.saturating_add(projection_drops));
    let truncated_fields_count = raw["truncated_fields_count"].as_u64();
    let events_complete = dropped_events_count == Some(0);
    let fields_complete = truncated_fields_count == Some(0);
    serde_json::Map::from_iter([
        ("events_complete".into(), json!(events_complete)),
        ("fields_complete".into(), json!(fields_complete)),
        (
            "lossless".into(),
            json!(
                events_complete
                    && fields_complete
                    && raw.get("truncated").is_none_or(|value| value == false)
            ),
        ),
        ("dropped_events_count".into(), json!(dropped_events_count)),
        (
            "truncated_fields_count".into(),
            json!(truncated_fields_count),
        ),
        (
            "omitted_fields".into(),
            json!(raw["omitted_fields"].is_array().then_some(omitted_fields)),
        ),
        (
            "init_events_preserved".into(),
            json!(raw["init_events_preserved"].as_u64()),
        ),
    ])
}

pub(super) fn media_pipeline(raw: &Value, window_ms: Option<(f64, f64)>) -> Value {
    let lifecycle = &raw["events"];
    let init_cap = opt_u64(raw, "init_events_preserved")
        .unwrap_or(0)
        .min(MAX_MEDIA_INIT_EVENTS as u64) as usize;
    let cap = MAX_MEDIA_PIPELINE_EVENTS + init_cap;
    let events: Vec<_> = recent_rows(lifecycle, cap, window_ms)
        .filter(|item| item["op"] != "appendBuffer")
        .filter_map(media_pipeline_event)
        .collect();
    let appends = raw.get("buffer_appends").unwrap_or(lifecycle);
    let buffer_appends: Vec<_> = recent_rows(appends, 40, window_ms)
        .filter(|item| item["op"] == "appendBuffer")
        .filter_map(media_pipeline_event)
        .collect();
    let raw_summary = &raw["append_summary"];
    let mut summary = append_summary(raw_summary);
    let by_session: Vec<_> = recent_rows(&raw_summary["by_session"], 16, None)
        .filter_map(|item| {
            let id = telemetry_id(&item["session_id"], "s")?;
            let mut session = append_summary(item);
            session.as_object_mut()?.extend(media_ownership(item));
            session["session_id"] = json!(id);
            Some(session)
        })
        .collect();
    summary["by_session"] = json!(by_session);
    let mut dropped = raw["dropped"].as_u64().unwrap_or_default();
    let total_appends = summary["total_count"].as_u64().unwrap_or_default();
    let appends = appends.as_array().map_or(&[][..], Vec::as_slice);
    let mut appends_dropped = raw["buffer_appends_dropped"].as_u64().unwrap_or_else(|| {
        let samples = appends
            .iter()
            .filter(|event| event["op"] == "appendBuffer")
            .count();
        total_appends.saturating_sub(samples as u64)
    });
    let mut range = if dropped > 0 || appends_dropped > 0 {
        sanitized_dropped_range(&raw["dropped_range"]).unwrap_or(Value::Null)
    } else {
        Value::Null
    };
    let lifecycle = lifecycle.as_array().map_or(&[][..], Vec::as_slice);
    let collector_drops = dropped.saturating_add(appends_dropped);
    for event in lifecycle[..lifecycle.len().saturating_sub(cap)]
        .iter()
        .filter(|event| event["op"] != "appendBuffer")
    {
        dropped = dropped.saturating_add(1);
        if let Some(epoch) = opt_u64(event, "epoch_ms") {
            include_dropped_epoch(&mut range, epoch);
        }
    }
    for event in appends[..appends.len().saturating_sub(40)]
        .iter()
        .filter(|event| event["op"] == "appendBuffer")
    {
        appends_dropped = appends_dropped.saturating_add(1);
        if let Some(epoch) = opt_u64(event, "epoch_ms") {
            include_dropped_epoch(&mut range, epoch);
        }
    }
    let mut result = json!({
        "events":events, "buffer_appends":buffer_appends, "append_summary":summary,
        "dropped":dropped, "buffer_appends_dropped":appends_dropped, "dropped_range":range
    });
    let projection_drops = dropped
        .saturating_add(appends_dropped)
        .saturating_sub(collector_drops);
    preserve_caller_stacks(&mut result, raw);
    result
        .as_object_mut()
        .expect("media pipeline object")
        .extend(event_loss(
            raw,
            projection_drops,
            &["caller_stack", "primary_caller"],
        ));
    result
}

pub(super) fn media_pipeline_drop_field(pipeline: &Value) -> &'static str {
    if pipeline["buffer_appends"]
        .as_array()
        .is_some_and(|rows| !rows.is_empty())
    {
        "buffer_appends"
    } else {
        "events"
    }
}

pub(super) fn drop_media_pipeline_event(pipeline: &mut Value) -> bool {
    let field = media_pipeline_drop_field(pipeline);
    let Some(event) = pipeline[field].as_array_mut().and_then(Vec::pop) else {
        return false;
    };
    if let Some(epoch) = opt_u64(&event, "epoch_ms") {
        include_dropped_epoch(&mut pipeline["dropped_range"], epoch);
    }
    let counter = if field == "events" {
        "dropped"
    } else {
        "buffer_appends_dropped"
    };
    let dropped = pipeline[counter]
        .as_u64()
        .unwrap_or_default()
        .saturating_add(1);
    pipeline[counter] = json!(dropped);
    pipeline["dropped_events_count"] = json!(pipeline["dropped_events_count"]
        .as_u64()
        .map(|count| count.saturating_add(1)));
    pipeline["events_complete"] = json!(false);
    pipeline["lossless"] = json!(false);
    if field == "events" {
        let init = pipeline["init_events_preserved"].as_u64();
        let remaining = pipeline[field].as_array().map_or(0, Vec::len) as u64;
        pipeline["init_events_preserved"] = json!(init.map(|count| count.min(remaining)));
    }
    true
}

#[cfg(feature = "zeus-qa-trace")]
pub(super) fn page_capture_script(
    id: &str,
    options: crate::ZeusAsyncCapture,
    lifetime: std::time::Duration,
    early: bool,
) -> String {
    let args = format!(
        "{},{},{},{},{}",
        json!(id),
        options.min_timer_ms,
        options.enabled,
        lifetime.as_millis().clamp(1, 120_000),
        early
    );
    let configure = format!("window.__zeusQaRuntimeDiag?.configure({args})");
    if early {
        format!(
            "if (window === window.top && !window.__zeusQaRuntimeDiag) {{ {YOUTUBE_TIMELINE_PRELOAD}; }}\nif (window === window.top) {{ {configure}; }} "
        )
    } else {
        configure
    }
}

#[cfg(feature = "zeus-qa-trace")]
fn page_async_id(value: &Value) -> Option<(&str, &str)> {
    let id = value.as_str()?;
    let (session, serial) = id.split_once(':')?;
    page_session_id(&json!(session))?;
    (serial.len() <= 20
        && serial.bytes().all(|byte| byte.is_ascii_digit())
        && serial.parse::<u64>().ok()? > 0)
        .then_some((session, id))
}

#[cfg(feature = "zeus-qa-trace")]
fn add_async_context(item: &Value, row: &mut Value) {
    let parent = page_async_id(&item["parent_event_id"]);
    let context = page_async_id(&item["async_context_id"]);
    if let (Some((session, parent)), Some((other, context))) = (parent, context) {
        if session == other && parent != context && item["causal_certainty"] == "direct" {
            row["parent_event_id"] = json!(parent);
            row["async_context_id"] = json!(context);
            row["causal_certainty"] = json!("direct");
        }
    }
}

#[cfg(feature = "zeus-qa-trace")]
pub(super) fn async_lifecycle(raw: &Value, window_ms: Option<(f64, f64)>) -> Value {
    sanitize_async_lifecycle(raw, window_ms, 256)
}

#[cfg(feature = "zeus-qa-trace")]
pub(super) fn sanitize_async_lifecycle(
    raw: &Value,
    window_ms: Option<(f64, f64)>,
    cap: usize,
) -> Value {
    const REASONS: &[&str] = &[
        "native_promise_then_unpatched_use_cdp_async_stack",
        "callbacks_registered_before_capture_unobserved",
        "event_listeners_require_document_start",
        "native_timer_argument_coercion_unobserved",
        "message_port_peer_or_delivery_unobserved",
        "async_api_unavailable_or_replaced",
        "abort_signal_listener_removal_unobserved",
        "message_port_cross_realm_or_unwrapped_sends_unobserved",
    ];
    let mut rejected = 0u64;
    let mut seen = std::collections::HashSet::new();
    let events: Vec<_> = recent_rows(&raw["events"], cap, window_ms)
        .filter_map(|item| {
            let validate = || {
                let (session, id) = page_async_id(&item["event_id"])?;
                let related_id = |key: &str| {
                    let (other, related) = page_async_id(&item[key])?;
                    (session == other && id != related).then_some(related)
                };
                let parent = if item["parent_event_id"].is_null() {
                    None
                } else {
                    Some(related_id("parent_event_id")?)
                };
                let kind = item["async_kind"].as_str()?;
                let phase = item["phase"].as_str()?;
                let (async_id, delay) = if matches!(kind, "timer" | "raf" | "microtask" | "message_channel" | "event_listener")
                    && matches!(phase, "registered" | "executed" | "completed" | "threw" | "cancelled")
                {
                    let delay = if kind == "timer" {
                        Some(opt_u64(item, "delay_ms").filter(|n| *n <= i32::MAX as u64)?)
                    } else {
                        None
                    };
                    (Some(related_id("async_id")?), delay)
                } else if phase == "invoked" && matches!(kind, "event_dispatch" | "media_operation" | "network_operation" | "dom_mutation" | "scriptlet") {
                    (None, None)
                } else {
                    return None;
                };
                if item["causal_certainty"] != "direct" {
                    return None;
                }
                let (stack, primary) = sanitized_caller_attribution(item);
                let mut row = json!({
                    "event_id":id,"parent_event_id":parent,"async_id":async_id,
                    "async_kind":kind,"phase":phase,"delay_ms":delay,
                    "epoch_ms":opt_u64(item, "epoch_ms")?,"t_ms":opt_u64(item, "t_ms")?,
                    "causal_certainty":"direct","async_stack_source":"page_observer","caller_stack":stack
                });
                preserve_caller_stack_hash(&mut row, item);
                if row.get("caller_stack_hash").is_some() {
                    row["primary_caller"] = json!(primary);
                }
                if phase == "invoked" {
                    let op = item["op"].as_str();
                    let valid_op = match kind {
                        "event_dispatch" => item["op"].is_null(),
                        "media_operation" => matches!(op, Some("src" | "srcObject" | "load" | "play" | "pause" |
                            "setAttribute" | "removeAttribute" | "appendBuffer" | "addSourceBuffer" |
                            "removeSourceBuffer" | "endOfStream" | "revokeObjectURL")),
                        "network_operation" => matches!(op, Some("fetch" | "send")),
                        "dom_mutation" => matches!(op, Some("appendChild" | "insertBefore" | "removeChild" |
                            "replaceChild" | "setAttribute" | "removeAttribute" | "toggleAttribute" |
                            "append" | "prepend" | "replaceChildren" | "remove" | "insertAdjacentHTML")),
                        "scriptlet" => matches!(op, Some("registered" | "hook_installed" | "invoked" | "handler_executed" |
                            "applied" | "mutation" | "state_change" | "error" | "skipped" | "injected" | "started")),
                        _ => false,
                    };
                    if !valid_op || kind != "event_dispatch" && (parent.is_none() || related_id("async_context_id").is_none()) {
                        return None;
                    }
                    row["op"] = json!(op);
                    row["async_context_id"] = json!(related_id("async_context_id"));
                    if kind == "network_operation" {
                        row["method"] = json!(item["method"].as_str().and_then(diagnostic_method));
                        row["url"] = json!(item["url"].as_str().and_then(diagnostic_origin_path));
                    }
                }
                if phase == "executed" {
                    row["registration_event_id"] = json!(related_id("registration_event_id"));
                    row["registration_parent_event_id"] = json!(related_id("registration_parent_event_id"));
                    row["registration_caller"] = json!(sanitized_caller_frame(&item["registration_caller"]));
                    row["dispatch_event_id"] = json!(related_id("dispatch_event_id"));
                }
                if kind == "event_listener" && phase == "executed" {
                    row["dispatch_parent_event_id"] = json!(related_id("dispatch_parent_event_id"));
                    row["dispatch_caller"] = json!(sanitized_caller_frame(&item["dispatch_caller"]));
                }
                Some(row)
            };
            let row = validate().filter(|_| seen.insert(item["event_id"].as_str().unwrap_or_default()));
            rejected += u64::from(row.is_none());
            row
        })
        .collect();
    let projection_drops = rejected.saturating_add(
        raw["events"]
            .as_array()
            .map_or(0, |rows| rows.len().saturating_sub(cap)) as u64,
    );
    let dropped_count = raw["dropped_count"]
        .as_u64()
        .map(|count| count.saturating_add(projection_drops));
    let truncated = if projection_drops > 0 || dropped_count.is_some_and(|count| count > 0) {
        Some(true)
    } else {
        raw["truncated"].as_bool()
    };
    let unobserved_reasons: Vec<_> = REASONS
        .iter()
        .copied()
        .filter(|reason| {
            raw["unobserved_reasons"]
                .as_array()
                .into_iter()
                .flatten()
                .take(REASONS.len())
                .any(|value| value == *reason)
        })
        .collect();
    let mut result = json!({
        "events":events,"total_events":opt_u64(raw, "total_events"),"dropped_count":dropped_count,
        "truncated":truncated,"unobserved_reasons":if raw.is_object() { json!(unobserved_reasons) } else {
            json!(["page_observer_unavailable","native_promise_then_unpatched_use_cdp_async_stack"])
        },
        "dropped_range":sanitized_dropped_range(&raw["dropped_range"])
    });
    preserve_caller_stacks(&mut result, raw);
    result
        .as_object_mut()
        .expect("async lifecycle object")
        .extend(event_loss(
            raw,
            projection_drops,
            &["caller_stack", "primary_caller"],
        ));
    result["events_complete"] =
        json!(result["events_complete"] == true && dropped_count == Some(0));
    result["lossless"] = json!(
        result["events_complete"] == true
            && result["fields_complete"] == true
            && truncated == Some(false)
    );
    result
}

#[cfg(all(feature = "zeus-qa-trace", test))]
pub(super) fn runtime_diagnostics(raw: &Value, window_ms: Option<(f64, f64)>) -> Value {
    capture_runtime_diagnostics(raw, window_ms, crate::ZeusAsyncCapture::default(), None)
}

#[cfg(feature = "zeus-qa-trace")]
pub(super) fn capture_runtime_diagnostics(
    raw: &Value,
    window_ms: Option<(f64, f64)>,
    options: crate::ZeusAsyncCapture,
    capture_id: Option<&str>,
) -> Value {
    let configured = capture_id
        .is_some_and(|id| raw["capture_id"] == id && raw["min_timer_ms"] == options.min_timer_ms);
    let minimum = if configured {
        options.min_timer_ms
    } else {
        250
    };
    let long_timers: Vec<_> = recent_rows(&raw["long_timers"], 1000, window_ms)
        .filter_map(|item| {
            if configured && raw["capture_id"] != item["capture_id"]
                || !configured && item["timer_kind"] == "interval"
            {
                return None;
            }
            let caller = item["caller"].as_str().and_then(|value| {
                let (function, coords) = value.split_once(':')?;
                let (line, column) = coords.split_once(':')?;
                (function.len() <= 80
                    && function.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"_.$<>".contains(&byte))
                    && line.parse::<u32>().is_ok() && column.parse::<u32>().is_ok()
                    )
                    .then(|| scriptlet_preview(&item["caller"]))
                    .flatten()
            }).unwrap_or_else(|| "unknown".to_owned());
            let scheduled = opt_u64(item, "scheduled_epoch_ms")?;
            let status = item["status"].as_str()?;
            let (fired, actual_delay, cleared) = match status {
                "pending" => (None, None, None),
                "fired" => (
                    Some(opt_u64(item, "fired_epoch_ms").filter(|epoch| *epoch >= scheduled)?),
                    Some(opt_u64(item, "actual_delay_ms")?),
                    (item["timer_kind"] == "interval")
                        .then(|| opt_u64(item, "cleared_epoch_ms").filter(|epoch| *epoch >= scheduled))
                        .flatten(),
                ),
                "cleared" => (
                    None,
                    None,
                    Some(opt_u64(item, "cleared_epoch_ms").filter(|epoch| *epoch >= scheduled)?),
                ),
                _ => return None,
            };
            let (caller_stack, primary_caller) = sanitized_caller_attribution(item);
            let mut row = json!({
                "timer_id":opt_u64(item, "timer_id").filter(|id| (1..=i32::MAX as u64).contains(id))?,
                "epoch_ms":scheduled, "scheduled_epoch_ms":scheduled,
                "t_ms":opt_u64(item, "t_ms")?,
                "delay_ms":opt_u64(item, "delay_ms").filter(|delay| (minimum..=i32::MAX as u64).contains(delay))?,
                "caller":caller, "caller_stack":caller_stack, "primary_caller":primary_caller,
                "status":status, "fired_epoch_ms":fired,
                "actual_delay_ms":actual_delay, "cleared_epoch_ms":cleared
            });
            preserve_caller_stack_hash(&mut row, item);
            if item["timer_kind"] == "interval" {
                row["timer_kind"] = json!("interval");
            }
            let triggered_requests: Vec<_> = item["triggered_requests"]
                .as_array()
                .into_iter()
                .flatten()
                .take(8)
                .filter_map(|request| {
                    let mut event = json!({
                        "method":diagnostic_method(request["method"].as_str()?)?,
                        "url":diagnostic_origin_path(request["url"].as_str()?)?,
                        "epoch_ms":opt_u64(request, "epoch_ms").filter(|epoch| fired.is_some_and(|fired| *epoch >= fired))?,
                        "t_ms":opt_u64(request, "t_ms")?
                    });
                    add_async_context(request, &mut event);
                    Some(event)
                })
                .collect();
            if !triggered_requests.is_empty() {
                row["triggered_requests"] = json!(triggered_requests);
            }
            if status == "fired" && item["triggered_requests_truncated"] == true {
                row["triggered_requests_truncated"] = json!(true);
            }
            Some(row)
        }).collect();
    let data_consumptions: Vec<_> = recent_rows(&raw["data_consumptions"], 40, window_ms)
        .filter_map(|item| {
            let kind = item["kind"].as_str()?;
            if !matches!(kind, "fetch_arraybuffer" | "xhr_binary" | "stream_read") {
                return None;
            }
            let mut row = json!({
                "epoch_ms":opt_u64(item, "epoch_ms")?,
                "t_ms":opt_u64(item, "t_ms")?,
                "kind":kind,
                "url":item["url"].as_str().and_then(diagnostic_origin_path),
                "byte_length":opt_u64(item, "byte_length").filter(|n| *n < (1 << 53)),
                "outcome_status":item["outcome_status"].as_str().filter(|status| *status == "unobserved"),
                "request_id":null, "correlation_status":"unknown", "candidate_request_ids":null
            });
            let epoch = opt_u64(item, "epoch_ms")?;
            let first = opt_u64(item, "first_epoch_ms").filter(|first| *first <= epoch);
            if let Some(first) = first {
                row["first_epoch_ms"] = json!(first);
            }
            if kind == "stream_read" {
                row["last_epoch_ms"] = json!(opt_u64(item, "last_epoch_ms")
                    .filter(|last| first.is_some_and(|first| (first..=epoch).contains(last))));
                row["chunk_count"] =
                    json!(opt_u64(item, "chunk_count").filter(|n| *n > 0 && *n < (1 << 53)));
                if let Some(count) = opt_u64(item, "read_count").filter(|n| *n > 0 && *n < (1 << 53)) {
                    row["read_count"] = json!(count);
                }
            }
            Some(row)
        })
        .collect();
    let dropped_long_timers = opt_u64(raw, "dropped_long_timers").unwrap_or(0);
    let mut result = json!({
        "long_timers":long_timers, "total_long_timers":opt_u64(raw, "total_long_timers").unwrap_or(0),
        "dropped_long_timers":dropped_long_timers,
        "dropped_long_timers_range":(dropped_long_timers > 0)
            .then(|| sanitized_dropped_range(&raw["dropped_long_timers_range"])).flatten(),
        "data_consumptions":data_consumptions, "retry_summary":[]
    });
    let (total, dropped) = if configured {
        let totals = &raw["captured_timers"];
        (
            opt_u64(totals, "total_events"),
            opt_u64(totals, "dropped_count"),
        )
    } else {
        (
            opt_u64(raw, "total_long_timers"),
            opt_u64(raw, "dropped_long_timers"),
        )
    };
    let available = (capture_id.is_none() || configured) && total.is_some();
    result["timers"] = json!({
        "min_timer_ms":minimum,"requested_min_timer_ms":options.min_timer_ms,
        "status":if available {"available"} else {"page_observer_unavailable"},
        "rows_field":"long_timers",
        "total_events":total,
        "dropped_count":dropped,"truncated":dropped.map(|n| n > 0)
    });
    let timer_loss = &raw["long_timers_summary"];
    result["timers"]
        .as_object_mut()
        .expect("timer summary object")
        .extend(event_loss(
            timer_loss,
            0,
            &["caller_stack", "primary_caller", "triggered_requests"],
        ));
    let timers = &mut result["timers"];
    timers["lossless"] = json!(timers["lossless"] == true && timers["truncated"] == false);
    if options.enabled {
        result["async_lifecycle"] = async_lifecycle(
            if configured {
                &raw["async_lifecycle"]
            } else {
                &Value::Null
            },
            window_ms,
        );
    }
    preserve_caller_stacks(&mut result, raw);
    result
}

#[cfg(feature = "zeus-qa-trace")]
pub(super) fn correlate_data_consumptions_with_network(
    runtime: &mut Value,
    network_responses: &[Value],
) {
    let Some(consumptions) = runtime["data_consumptions"].as_array_mut() else {
        return;
    };
    let exact_path = |value: &str| {
        diagnostic_origin_path(value)
            .filter(|path| path.len() < MAX_PATH_LENGTH && !path.contains("[redacted]"))
    };
    let responses: Vec<_> = network_responses
        .iter()
        .filter_map(|row| {
            let id = scriptlet_request_id(&row["request_id"])?;
            let url = row["url"].as_str().and_then(exact_path).or_else(|| {
                let origin = row["origin"].as_str()?;
                let path = row["path"].as_str()?.strip_prefix('/')?;
                exact_path(&format!("{origin}/{path}"))
            })?;
            let start = opt_u64(row, "started_epoch_ms")?;
            let end =
                opt_u64(row, "finished_epoch_ms").or_else(|| opt_u64(row, "response_epoch_ms"))?;
            (start <= end).then_some((id, url, start, end))
        })
        .collect();
    for row in consumptions {
        row["request_id"] = Value::Null;
        row["correlation_status"] = json!("unknown");
        row["candidate_request_ids"] = Value::Null;
        let Some((url, end)) = row["url"]
            .as_str()
            .and_then(exact_path)
            .zip(opt_u64(row, "epoch_ms"))
        else {
            continue;
        };
        let start = opt_u64(row, "first_epoch_ms").unwrap_or(end);
        let mut candidates = Vec::new();
        for (id, path, response_start, response_end) in &responses {
            if url == *path
                && start <= *response_end
                && *response_start <= end
                && !candidates.contains(id)
            {
                candidates.push(*id);
                if candidates.len() == 6 {
                    break;
                }
            }
        }
        match candidates.as_slice() {
            [] => {}
            [id] => {
                row["request_id"] = json!(id);
                row["correlation_status"] = json!("confirmed");
            }
            _ => {
                row["correlation_status"] = json!("inferred");
                row["candidate_request_ids"] = json!(candidates);
            }
        }
    }
}

pub(super) fn youtube_timeline_event(item: &Value) -> Option<Value> {
    const MAX_MS: u64 = (1 << 53) - 1;
    let t_ms = opt_u64(item, "t_ms").filter(|n| *n <= MAX_MS)?;
    let mut event = match item.get("kind")?.as_str()? {
        "nav_start_ms" => {
            let ev = item.get("ev")?.as_str()?;
            if !matches!(ev, "yt-navigate-start" | "yt-navigate-finish") {
                return None;
            }
            let path = match item.get("path")?.as_str()? {
                route @ ("/" | "/watch" | "/shorts" | "/live" | "/clip" | "/embed" | "/feed"
                | "/results" | "/playlist") => route,
                _ => "/[redacted]",
            };
            Some(json!({ "kind": "nav_start_ms", "t_ms": t_ms, "ev": ev, "path": path }))
        }
        "media_events" => {
            let ev = item.get("ev")?.as_str()?;
            if !matches!(
                ev,
                "loadstart"
                    | "loadedmetadata"
                    | "loadeddata"
                    | "canplay"
                    | "playing"
                    | "waiting"
                    | "stalled"
                    | "error"
            ) {
                return None;
            }
            let rs = opt_u64(item, "rs").filter(|n| *n <= 4)?;
            let ns = opt_u64(item, "ns").filter(|n| *n <= 3)?;
            let ct = match item.get("ct")? {
                Value::Null => None,
                _ => {
                    let seconds =
                        opt_f64(item, "ct").filter(|n| n.abs() <= MAX_MS as f64 / 1000.0)?;
                    Some((seconds * 100.0).round() / 100.0)
                }
            };
            Some(
                json!({ "kind": "media_events", "t_ms": t_ms, "ev": ev, "rs": rs, "ns": ns, "ct": ct }),
            )
        }
        "ad_state" => Some(json!({
            "kind": "ad_state",
            "t_ms": t_ms,
            "ad_showing": item.get("ad_showing")?.as_bool()?,
            "ad_interrupting": item.get("ad_interrupting")?.as_bool()?,
        })),
        "player_api" => {
            let path = item.get("path")?.as_str()?;
            if !matches!(path, "/youtubei/v1/player" | "/youtubei/v1/next") {
                return None;
            }
            let dur_ms = opt_u64(item, "dur_ms").filter(|n| *n <= MAX_MS)?;
            let status = match item.get("status")? {
                Value::Null => None,
                _ => Some(opt_u64(item, "status").filter(|n| matches!(n, 0 | 100..=599))?),
            };
            Some(json!({
                "kind": "player_api", "t_ms": t_ms, "dur_ms": dur_ms, "path": path, "status": status,
            }))
        }
        _ => None,
    }?;
    if let Some(epoch_ms) = opt_u64(item, "epoch_ms").filter(|n| (1..=MAX_MS).contains(n)) {
        event["epoch_ms"] = json!(epoch_ms);
    }
    Some(event)
}

fn read_reply(reply: &str) -> Option<Value> {
    if reply.len() > MAX_REPLY_BYTES {
        return None;
    }
    let reply: Value = serde_json::from_str(reply).ok()?;
    if reply.get("exceptionDetails").is_some() || reply.get("error").is_some() {
        return None;
    }
    let raw = reply.pointer("/result/value")?;
    let origin = origin_path(raw.get("origin_path")?.as_str()?)?;
    let mut youtube_timeline = std::collections::VecDeque::new();
    if matches!(
        url::Url::parse(&origin).ok()?.host_str(),
        Some("www.youtube.com" | "m.youtube.com")
    ) {
        if let Some(events) = raw.get("youtube_timeline").and_then(Value::as_array) {
            youtube_timeline.extend(
                events[events.len().saturating_sub(MAX_TIMELINE_EVENTS)..]
                    .iter()
                    .filter_map(youtube_timeline_event),
            );
        }
    }
    let title: String = raw.get("title")?.as_str()?.chars().take(120).collect();
    let nav = raw.get("navigation")?;
    let navigation = json!({
        "ttfb_ms": opt_u64(nav, "ttfb_ms"),
        "dom_interactive_ms": opt_u64(nav, "dom_interactive_ms"),
        "dom_content_loaded_ms": opt_u64(nav, "dom_content_loaded_ms"),
        "load_event_ms": opt_u64(nav, "load_event_ms"),
    });
    let mut media = Vec::new();
    for item in raw.get("media")?.as_array()?.iter().take(4) {
        let ready_state = u8::try_from(item.get("ready_state")?.as_u64()?).ok()?;
        let network_state = u8::try_from(item.get("network_state")?.as_u64()?).ok()?;
        let paused = item.get("paused")?.as_bool()?;
        let ended = item.get("ended")?.as_bool()?;
        let error_code = item
            .get("error_code")
            .and_then(Value::as_u64)
            .and_then(|n| u8::try_from(n).ok());
        media.push(json!({
            "ready_state": ready_state,
            "network_state": network_state,
            "t_ms": opt_u64(item, "t_ms"),
            "epoch_ms": opt_u64(item, "epoch_ms"),
            "current_time": opt_f64(item, "current_time"),
            "duration": opt_f64(item, "duration"),
            "paused": paused,
            "ended": ended,
            "playback_rate": opt_f64(item, "playback_rate"),
            "error_code": error_code,
            "buffered_end": opt_f64(item, "buffered_end"),
        }));
    }
    let youtube = match raw.get("youtube") {
        Some(Value::Null) | None => Value::Null,
        Some(yt) => json!({
            "ad_showing": yt.get("ad_showing")?.as_bool()?,
            "ad_interrupting": yt.get("ad_interrupting")?.as_bool()?,
            "player_state": yt.get("player_state").and_then(Value::as_i64).and_then(|n| i32::try_from(n).ok()),
            "zephium_marker": yt.get("zephium_marker")?.as_bool()?,
        }),
    };
    let mut slow_resources = Vec::new();
    for entry in raw.get("slow_resources")?.as_array()?.iter().take(20) {
        let Some(path) = entry
            .get("path")
            .and_then(Value::as_str)
            .and_then(origin_path)
        else {
            continue;
        };
        let initiator: String = entry
            .get("initiator")
            .and_then(Value::as_str)
            .unwrap_or("")
            .chars()
            .take(32)
            .collect();
        let status = entry
            .get("status")
            .and_then(Value::as_u64)
            .and_then(|n| u16::try_from(n).ok());
        slow_resources.push(json!({
            "path": path,
            "initiator": initiator,
            "duration_ms": opt_u64(entry, "duration_ms"),
            "transfer_size": opt_u64(entry, "transfer_size"),
            "t_ms": opt_u64(entry, "t_ms"),
            "epoch_ms": opt_u64(entry, "epoch_ms"),
            "status": status,
        }));
    }
    let mut pipeline = media_pipeline(&raw["media_pipeline"], None);
    loop {
        let mut telemetry = json!({
            "origin_path": origin,
            "clock_origin_epoch_ms": opt_u64(raw, "clock_origin_epoch_ms"),
            "epoch_ms": opt_u64(raw, "epoch_ms"),
            "title": title,
            "navigation": navigation,
            "media": media,
            "media_pipeline": pipeline,
            "youtube": youtube,
            "youtube_timeline": youtube_timeline,
            "slow_resources": slow_resources,
        });
        if serde_json::to_vec_pretty(&telemetry).ok()?.len() <= MAX_PRETTY_TELEMETRY_BYTES {
            preserve_caller_stacks(&mut telemetry, raw);
            return Some(telemetry);
        }
        // Preserve the startup sequence ahead of unrelated resource snapshots.
        if slow_resources.pop().is_none() && !drop_media_pipeline_event(&mut pipeline) {
            youtube_timeline.pop_front()?;
        }
    }
}

pub(crate) fn sample(
    view: &wry::WebView,
    deadline: Instant,
    done: impl FnOnce(Option<Value>) + Send + 'static,
) {
    let timeout = deadline
        .saturating_duration_since(Instant::now())
        .as_millis();
    if timeout == 0 {
        done(None);
        return;
    }
    let parameters = HSTRING::from(
        json!({
            "expression": EXPRESSION,
            "returnByValue": true,
            "awaitPromise": false,
            "silent": true,
            "timeout": timeout as u64
        })
        .to_string(),
    );
    let mut done = Some(done);
    let handler =
        CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |status, reply| {
            if let Some(done) = done.take() {
                let telemetry = if status.is_ok() && Instant::now() < deadline {
                    read_reply(&reply)
                } else {
                    None
                };
                done(telemetry);
            }
            Ok(())
        }));
    // SAFETY: dispatch uses an existing STA-bound WebView2 on the host thread.
    // Failed dispatch drops the completion and closes the caller's channel.
    let _ = unsafe {
        view.webview().CallDevToolsProtocolMethod(
            &HSTRING::from("Runtime.evaluate"),
            &parameters,
            &handler,
        )
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "zeus-qa-trace")]
    #[test]
    fn clock_skew_is_populated_for_a_page_epoch() {
        assert!(clock_skew_ms(&json!(epoch_ms())).is_some());
        assert_eq!(clock_skew_ms(&json!(i64::MIN)), None);
        assert_eq!(clock_skew_ms(&json!(i64::MIN as f64)), None);
        assert!(clock_skew_ms(&json!(epoch_ms() as f64)).is_some());
        assert_eq!(clock_skew_ms(&json!(epoch_ms() as f64 + 0.25)), None);
        assert_eq!(clock_skew_ms(&Value::Null), None);
    }

    #[cfg(feature = "zeus-qa-trace")]
    #[test]
    fn spa_transition_paths_and_media_reuse_fields_are_sanitized() {
        let item = json!({
            "seq":1,"trigger":"pushState", "epoch_ms":100.0,"t_ms":5.0,
            "from_path":"https://u:secret@example.test/start?key=secret#secret",
            "to_path":"https://example.test/token/secret",
            "pre_transition_session_id":"s1", "first_playing_session_id":"s2",
            "awaiting_new_session":false, "first_playing_since_transition_ms":2.0
        });
        let mut events = vec![item; 61];
        events[0]["seq"] = json!(9);
        events[1]["trigger"] = json!("secret");
        let transitions = navigation_transitions(&json!({"events":events}));
        assert_eq!(transitions.len(), 59);
        assert_eq!(transitions[0]["seq"], 1);
        assert_eq!(transitions[0]["from_path"], "https://example.test/start");
        assert_eq!(
            transitions[0]["to_path"],
            "https://example.test/token/[redacted]"
        );
        assert_eq!(transitions[0]["first_playing_since_transition_ms"], 2);
        let mut stale = transitions[0].clone();
        stale["first_playing_session_id"] = json!("s1");
        let stale = navigation_transitions(&json!({"events":[stale]}));
        assert!(stale[0]["first_playing_since_transition_ms"].is_null());
        let media = media_pipeline_event(&json!({
            "kind":"media_element","tag":"video","ev":"loadstart","t_ms":7.0,"epoch_ms":102.0,
            "media_instance_id":"m1","playback_session_id":"s2","lifecycle_phase":"reused",
            "recreation_reason":"spa_transition",
            "state_diff":{"prev_session_id":"s1","prev_ready_state":4,"prev_network_state":2,
                "prev_error_code":404,"elapsed_since_prev_ms":0.5,"spa_nav_seq":1,"url":"secret"}
        }))
        .unwrap();
        assert_eq!(media["media_instance_id"], "m1");
        assert_eq!(media["recreation_reason"], "spa_transition");
        assert_eq!(
            media["state_diff"],
            json!({
                "prev_session_id":"s1","prev_ready_state":4,"prev_network_state":2,
                "prev_error_code":null,"elapsed_since_prev_ms":null,"spa_nav_seq":1
            })
        );
    }

    #[cfg(feature = "zeus-qa-trace")]
    #[test]
    fn pooled_caller_stacks_survive_native_projection() {
        let hash = "stk_0123456789abcdef";
        let primary = json!({
            "fn_name":"tick", "origin":"https://example.test", "path":"/app.js",
            "line":42, "col":7, "script_origin_kind":"same_origin_page"
        });
        let mut frame = primary.clone();
        frame["role"] = json!("subject");
        let entry = json!({"stack_hash":hash, "frames":[frame], "frame_count":1});
        let mut invalid_entry = entry.clone();
        invalid_entry["stack_hash"] = json!("stk_ffffffffffffffff");
        invalid_entry["frame_count"] = json!(2);
        let mut timer = json!({
            "epoch_ms":102, "scheduled_epoch_ms":102, "timer_id":1,
            "t_ms":2, "delay_ms":1000, "status":"pending",
            "caller_stack":null, "caller_stack_hash":hash, "primary_caller":primary
        });
        let mut invalid_timer = timer.clone();
        invalid_timer["caller_stack_hash"] = json!("stk_not_hex");
        let result = runtime_diagnostics(
            &json!({"long_timers":[timer, invalid_timer],"caller_stacks":[entry, invalid_entry]}),
            None,
        );
        assert_eq!(result["caller_stacks"], json!([entry]));
        assert_eq!(result["long_timers"][0]["caller_stack_hash"], hash);
        assert_eq!(result["long_timers"][0]["caller_stack"], Value::Null);
        assert_eq!(result["long_timers"][0]["primary_caller"], primary);
        assert!(result["long_timers"][1].get("caller_stack_hash").is_none());
        assert_eq!(result["long_timers"][1]["primary_caller"], Value::Null);

        timer["scriptlet"] = json!("fixture");
        timer["phase"] = json!("invoked");
        let scriptlet = scriptlet_trace_event(&timer).unwrap();
        assert_eq!(scriptlet["caller_stack_hash"], hash);
        assert_eq!(scriptlet["primary_caller"], primary);

        let sample = read_reply(
            &json!({"result":{"value":{
                "origin_path":"https://example.test/", "epoch_ms":102, "title":"fixture",
                "navigation":{}, "media":[], "slow_resources":[],
                "caller_stacks":[entry]
            }}})
            .to_string(),
        )
        .unwrap();
        assert_eq!(sample["caller_stacks"], json!([entry]));
    }

    #[test]
    fn scriptlet_caller_stack_preserves_current_and_legacy_source_urls() {
        let frames = json!([
            {
                "fn_name": "scriptlet",
                "origin": "zeus-scriptlet://scriptlets",
                "path": "/profile-program-000abcde.js",
                "line": 1, "col": 2, "script_origin_kind": "zeus_scriptlet", "role": "subject"
            },
            {
                "fn_name": "scriptlet",
                "origin": "zeus-scriptlet://profile-program@000abcde.js",
                "path": "/",
                "line": 1, "col": 2, "script_origin_kind": "zeus_scriptlet", "role": "subject"
            }
        ]);
        assert_eq!(sanitized_caller_stack(&frames).as_ref(), frames.as_array());
        for origin in [
            "zeus-scriptlet://".to_owned(),
            "zeus-scriptlet://scriptlets/path.js".to_owned(),
            "https://scriptlets".to_owned(),
            format!("zeus-scriptlet://{}", "x".repeat(144)),
        ] {
            assert_eq!(
                sanitized_caller_origin(&json!(origin), "zeus_scriptlet"),
                None
            );
        }
        assert!(
            YOUTUBE_TIMELINE_PRELOAD
                .contains(r"else if (__test(/^zeus-scriptlet:\/\//i, location))")
        );
    }

    #[test]
    fn scriptlet_caller_stack_rebuilds_primary_and_bounds_untrusted_frames() {
        let wrapper = json!({
            "fn_name":"Object.apply","role":"wrapper","script_origin_kind":"extension_or_internal",
            "origin":"edge-extension://fixture/hidden?token=secret#frag","path":"/bridge.js#frag",
            "line":0,"col":0,"untrusted":"secret"
        });
        let subject = json!({
            "fn_name":"businessLogic","role":"subject","script_origin_kind":"third_party_script",
            "origin":"https://fixture-user:fixture-password@cdn.example.test:8443/private?token=secret#frag",
            "path":"/lib.js?token=secret#frag","line":42,"col":3
        });
        let mut entries = vec![wrapper.clone(), subject.clone()];
        entries.extend(std::iter::repeat_n(subject.clone(), 8));
        let input = json!({
            "scriptlet":"sample","phase":"mutation","caller":"businessLogic:42:3",
            "caller_source":"page_or_scriptlet","caller_stack":entries,"primary_caller":wrapper
        });
        let row = scriptlet_trace_event(&input).unwrap();
        let stack = row["caller_stack"].as_array().unwrap();
        assert_eq!(stack.len(), 8);
        assert_eq!(
            stack[0],
            json!({"fn_name":"Object.apply","role":"wrapper","script_origin_kind":"extension_or_internal",
                "origin":"edge-extension://fixture","path":"/bridge.js","line":0,"col":0})
        );
        let primary = json!({"fn_name":"businessLogic","script_origin_kind":"third_party_script",
            "origin":"https://cdn.example.test:8443","path":"/lib.js","line":42,"col":3});
        assert_eq!(row["primary_caller"], primary);
        assert_eq!(row["caller"], "businessLogic:42:3");
        assert_eq!(row["caller_source"], "page_or_scriptlet");
        assert!(!row.to_string().contains("secret"));
        assert!(!row.to_string().contains("fixture-user"));

        for (key, invalid) in [
            ("role", json!("observer")),
            ("script_origin_kind", json!("page")),
            ("fn_name", json!("__qaRecord")),
            ("line", json!(-1)),
            ("col", json!(1.5)),
        ] {
            let mut frame = subject.clone();
            frame[key] = invalid;
            assert!(sanitized_caller_stack(&json!([frame])).is_none(), "{key}");
        }
        assert_eq!(
            sanitized_caller_attribution(&json!({"caller_stack":[wrapper]})).1,
            None
        );
        assert_eq!(
            sanitized_caller_attribution(&json!({"primary_caller":subject})),
            (None, None)
        );

        let mut frame = subject;
        frame["path"] = json!("/%74oken/private");
        frame["fn_name"] = json!("readPassword");
        let clean = sanitized_caller_frame(&frame).unwrap();
        assert_eq!(clean["path"], "/[redacted]");
        assert_eq!(clean["fn_name"], "<anonymous>");
        frame["path"] = json!(format!("/{}%20.js", "x".repeat(126)));
        assert_eq!(
            sanitized_caller_frame(&frame).unwrap()["path"],
            format!("/{}", "x".repeat(126))
        );
        frame["script_origin_kind"] = json!("injected_or_eval");
        let clean = sanitized_caller_frame(&frame).unwrap();
        assert!(clean["origin"].is_null() && clean["path"].is_null());
    }

    #[cfg(feature = "zeus-qa-trace")]
    #[test]
    fn zeus_developer_page_capture_checks_session_ids_and_sanitizes_lifecycle() {
        let options = crate::ZeusAsyncCapture {
            min_timer_ms: 0,
            enabled: true,
            ..crate::ZeusAsyncCapture::default()
        };
        let raw = json!({
            "capture_id":"run1","min_timer_ms":0,"captured_timers":{"total_events":2,"dropped_count":1},
            "long_timers":[
                {"capture_id":"run1","timer_id":1,"scheduled_epoch_ms":10,"t_ms":10,"delay_ms":0,"status":"pending"},
                {"capture_id":"old","timer_id":2,"scheduled_epoch_ms":11,"t_ms":11,"delay_ms":10,"status":"pending"}
            ],
            "long_timers_summary":{
                "dropped_events_count":1,"truncated_fields_count":1,
                "omitted_fields":["triggered_requests"],"init_events_preserved":1
            },
            "async_lifecycle":{
                "total_events":3,"dropped_count":1,
                "dropped_events_count":1,"truncated_fields_count":1,
                "omitted_fields":["caller_stack","caller_stack","untrusted"],"init_events_preserved":0,
                "unobserved_reasons":["native_promise_then_unpatched_use_cdp_async_stack","untrusted"],
                "events":[
                    {"event_id":"pg_1_test:1","async_id":"pg_1_test:2","async_kind":"timer","phase":"registered",
                        "delay_ms":0,"epoch_ms":10,"t_ms":10,"causal_certainty":"direct","secret":"hidden"},
                    {"event_id":"pg_1_test:3","async_id":"pg_1_test:2","async_kind":"timer","phase":"executed",
                        "parent_event_id":"pg_2_test:1","delay_ms":0,"epoch_ms":10,"t_ms":10,"causal_certainty":"direct"}
                ]
            }
        });
        let result = capture_runtime_diagnostics(&raw, None, options, Some("run1"));
        assert_eq!(result["timers"]["dropped_count"], 1);
        assert_eq!(result["timers"]["truncated"], true);
        assert_eq!(result["timers"]["truncated_fields_count"], 1);
        assert_eq!(
            result["timers"]["omitted_fields"],
            json!(["triggered_requests"])
        );
        assert_eq!(result["timers"]["init_events_preserved"], 1);
        assert_eq!(result["long_timers"].as_array().unwrap().len(), 1);
        assert_eq!(result["long_timers"][0]["delay_ms"], 0);
        let lifecycle = &result["async_lifecycle"];
        assert_eq!(lifecycle["dropped_count"], 2);
        assert_eq!(lifecycle["dropped_events_count"], 2);
        assert_eq!(lifecycle["truncated_fields_count"], 1);
        assert_eq!(lifecycle["omitted_fields"], json!(["caller_stack"]));
        assert_eq!(lifecycle["events"].as_array().unwrap().len(), 1);
        assert_eq!(
            lifecycle["events"][0]["async_stack_source"],
            "page_observer"
        );
        assert!(lifecycle["events"][0].get("secret").is_none());
        assert_eq!(lifecycle["unobserved_reasons"].as_array().unwrap().len(), 1);

        let absent = capture_runtime_diagnostics(&raw, None, options, Some("expired"));
        assert_eq!(absent["timers"]["status"], "page_observer_unavailable");
        assert_eq!(absent["long_timers"], json!([]));
        assert!(absent["async_lifecycle"]["total_events"].is_null());
    }

    #[test]
    fn runtime_rows_are_windowed_and_redacted_with_document_timer_total() {
        let rows = runtime_diagnostics(
            &json!({
                "total_long_timers":75,
                "dropped_long_timers":3,
                "dropped_long_timers_range":{"from_epoch_ms":104,"to_epoch_ms":108,"untrusted":"secret"},
                "long_timers":[
                    {"timer_id":1,"t_ms":10,"scheduled_epoch_ms":110,"delay_ms":500,"caller":"tick:12:9","status":"pending"},
                    {"timer_id":2,"t_ms":20,"scheduled_epoch_ms":120,"delay_ms":250,"caller":"https://example.test/?token=secret",
                        "status":"fired","fired_epoch_ms":380,"actual_delay_ms":260,"triggered_requests":[
                            {"method":"post","url":"https://u:p@example.test/api?token=secret#frag",
                                "epoch_ms":381,"t_ms":281,"body":"secret"},
                            {"method":"GET","url":"file:///private","epoch_ms":381,"t_ms":281},
                            {"method":"GET","url":"https://example.test/early","epoch_ms":379,"t_ms":279}
                        ]},
                    {"timer_id":3,"t_ms":21,"scheduled_epoch_ms":121,"delay_ms":200,"caller":"short:12:9","status":"pending"},
                    {"timer_id":4,"t_ms":22,"scheduled_epoch_ms":122,"delay_ms":600,"caller":"tick:12:9",
                        "caller_stack":[{"fn_name":"tick","role":"subject","script_origin_kind":"same_origin_page",
                            "origin":"https://example.test/private?token=secret","path":"/timer.js#frag","line":12,"col":9}],
                        "status":"cleared","cleared_epoch_ms":123}
                ],
                "data_consumptions":[
                    {"t_ms":21,"epoch_ms":121,"kind":"xhr_binary","url":"https://u:p@example.test/api?token=secret#frag","byte_length":2048},
                    {"t_ms":22,"epoch_ms":122,"kind":"fetch_text","url":"https://example.test/api","byte_length":10},
                    {"t_ms":22,"epoch_ms":122,"kind":"stream_read","url":"https://example.test/stream?secret=key",
                        "read_count":3,"outcome_status":"unobserved","first_epoch_ms":120,"last_epoch_ms":122}
                ]
            }),
            Some((20.0, 22.0)),
        );
        assert_eq!(rows["total_long_timers"], 75);
        assert_eq!(rows["dropped_long_timers"], 3);
        assert_eq!(
            rows["dropped_long_timers_range"],
            json!({"from_epoch_ms":104,"to_epoch_ms":108})
        );
        assert_eq!(
            rows["long_timers"],
            json!([
                {"timer_id":2,"t_ms":20,"epoch_ms":120,"scheduled_epoch_ms":120,"delay_ms":250,"caller":"unknown",
                    "caller_stack":null,"primary_caller":null,
                    "status":"fired","fired_epoch_ms":380,"actual_delay_ms":260,"cleared_epoch_ms":null,
                    "triggered_requests":[{"method":"POST","url":"https://example.test/api","epoch_ms":381,"t_ms":281}]},
                {"timer_id":4,"t_ms":22,"epoch_ms":122,"scheduled_epoch_ms":122,"delay_ms":600,"caller":"tick:12:9",
                    "caller_stack":[{"fn_name":"tick","role":"subject","script_origin_kind":"same_origin_page",
                        "origin":"https://example.test","path":"/timer.js","line":12,"col":9}],
                    "primary_caller":{"fn_name":"tick","script_origin_kind":"same_origin_page",
                        "origin":"https://example.test","path":"/timer.js","line":12,"col":9},
                    "status":"cleared","fired_epoch_ms":null,"actual_delay_ms":null,"cleared_epoch_ms":123}
            ])
        );
        assert_eq!(
            rows["data_consumptions"],
            json!([{
                "t_ms":21,"epoch_ms":121,"kind":"xhr_binary","url":"https://example.test/api","byte_length":2048,
                "outcome_status":null,"request_id":null,"correlation_status":"unknown","candidate_request_ids":null
            }, {
                "t_ms":22,"epoch_ms":122,"kind":"stream_read","url":"https://example.test/stream",
                "byte_length":null,"chunk_count":null,"read_count":3,"first_epoch_ms":120,"last_epoch_ms":122,
                "outcome_status":"unobserved","request_id":null,"correlation_status":"unknown","candidate_request_ids":null
            }])
        );
    }

    #[cfg(feature = "zeus-qa-trace")]
    #[test]
    fn data_consumption_correlation_requires_a_unique_overlapping_request() {
        let mut runtime = runtime_diagnostics(
            &json!({"data_consumptions":[
                {"kind":"fetch_arraybuffer","url":"https://example.test/media?private=1","t_ms":12,"epoch_ms":112,
                    "request_id":"forged","correlation_status":"confirmed"},
                {"kind":"stream_read","url":"https://example.test/media","t_ms":30,"epoch_ms":130,
                    "first_epoch_ms":111,"last_epoch_ms":130},
                {"kind":"xhr_binary","t_ms":12,"epoch_ms":112,"byte_length":0},
                {"kind":"fetch_arraybuffer","url":"https://example.test/media","t_ms":40,"epoch_ms":140},
                {"kind":"fetch_arraybuffer","url":"https://example.test/token/one","t_ms":12,"epoch_ms":112}
            ]}),
            None,
        );
        let mut network = vec![
            json!({"request_id":"req1","origin":"https://example.test","path":"/media",
                "started_epoch_ms":100,"finished_epoch_ms":114}),
            json!({"request_id":"req1","url":"https://example.test/media","started_epoch_ms":100,"response_epoch_ms":112}),
            json!({"request_id":"other","url":"https://else.test/media","started_epoch_ms":100,"finished_epoch_ms":150}),
            json!({"request_id":"redacted","url":"https://example.test/token/two","started_epoch_ms":100,"finished_epoch_ms":150}),
        ];
        network.extend((2..=9).map(|i| {
            json!({"request_id":format!("req{i}"),
            "url":"https://example.test/media","started_epoch_ms":115,"finished_epoch_ms":130})
        }));
        correlate_data_consumptions_with_network(&mut runtime, &network);
        let rows = runtime["data_consumptions"].as_array().unwrap();
        assert_eq!(rows[0]["request_id"], "req1");
        assert_eq!(rows[0]["correlation_status"], "confirmed");
        assert!(rows[0]["candidate_request_ids"].is_null());
        assert_eq!(rows[1]["correlation_status"], "inferred");
        assert!(rows[1]["request_id"].is_null());
        assert_eq!(
            rows[1]["candidate_request_ids"],
            json!(["req1", "req2", "req3", "req4", "req5", "req6"])
        );
        for row in &rows[2..] {
            assert_eq!(row["correlation_status"], "unknown");
            assert!(row["request_id"].is_null());
            assert!(row["candidate_request_ids"].is_null());
        }
        assert!(rows[2]["url"].is_null());
        assert_eq!(rows[2]["byte_length"], 0);
    }

    #[cfg(feature = "zeus-qa-trace")]
    #[test]
    fn spa_sanitizer_accepts_navigation_and_url_change_without_queries() {
        let mut transition = json!({
            "seq":1, "trigger":"navigation_api", "query_changed":true, "epoch_ms":20, "t_ms":10,
            "from_path":"https://example.test/watch?v=secret_a", "to_path":"https://example.test/watch?v=secret_b"
        });
        let nav = navigation_transitions(&json!({"events":[transition.clone()]}));
        assert_eq!(nav[0]["query_changed"], true);
        assert!(!nav[0].to_string().contains("secret"));
        transition["trigger"] = json!("url_change");
        transition["to_path"] = json!("https://example.test/elsewhere?v=secret_b");
        let nav = navigation_transitions(&json!({"events":[transition]}));
        assert_eq!(nav[0]["trigger"], "url_change");
        assert_eq!(nav[0]["query_changed"], false);
    }

    #[test]
    fn media_pipeline_sanitizes_buffer_metrics_and_close_reasons() {
        let result = media_pipeline(
            &json!({"buffer_appends":[
                {"kind":"mse","op":"appendBuffer","t_ms":5,"epoch_ms":10,
                    "byte_length":4096,"buffered_end":6.25,"mime":"audio/mp4","session_id":"s2","media_instance_id":"m1",
                    "media_source_id":"ms_1","ownership_status":"confirmed"},
                {"kind":"mse","op":"appendBuffer","t_ms":6,"epoch_ms":11,
                    "byte_length":-1,"buffered_end":-2,"session_id":"s2","media_instance_id":"m1",
                    "media_source_id":"ms_2","ownership_status":"unknown","outcome_status":"threw","reason":"QuotaExceededError"}
            ],"append_summary":{
                "total_count":100,"total_bytes":4096,"first_append_epoch_ms":10,"last_append_epoch_ms":11,
                "by_mime":{"audio/mp4":{"count":100,"bytes":4096},"https://example.test/?token=secret":{"count":1,"bytes":4}},
                "by_session":[{"session_id":"s2","total_count":1,"total_bytes":4096,
                    "media_source_id":"ms_1","media_instance_id":"m1","ownership_status":"confirmed",
                    "first_append_epoch_ms":10,"last_append_epoch_ms":10,"by_mime":{"audio/mp4":{"count":1,"bytes":4096}}},
                    {"session_id":"secret"}]
            },"events":[
                {"kind":"mse","op":"sourceended","t_ms":7,"epoch_ms":12,
                    "end_reason":"decode","close_reason":"end_of_stream_decode"},
                {"kind":"mse","op":"sourceclose","t_ms":8,"epoch_ms":13,
                    "end_reason":"secret","close_reason":"secret"},
                {"kind":"mse","op":"buffer_abort","t_ms":9,"epoch_ms":14,"mime":"audio/mp4",
                    "media_source_id":"ms_1","session_id":"s2","media_instance_id":"m1","ownership_status":"inferred"},
                {"kind":"media_element","tag":"video","ev":"loadstart","t_ms":10,"epoch_ms":15,
                    "recreation_reason":"secret"}
            ]}),
            None,
        );
        let events = result["events"].as_array().unwrap();
        let appends = result["buffer_appends"].as_array().unwrap();
        assert_eq!(events.len(), 4);
        assert_eq!(appends.len(), 2);
        assert_eq!(appends[0]["byte_length"], 4096);
        assert_eq!(appends[0]["buffered_end"], 6.25);
        assert_eq!(appends[0]["session_id"], "s2");
        assert_eq!(appends[0]["media_instance_id"], "m1");
        assert_eq!(appends[0]["media_source_id"], "ms_1");
        assert_eq!(appends[0]["ownership_status"], "confirmed");
        assert_eq!(
            result["append_summary"]["by_session"],
            json!([{
                "session_id":"s2","total_count":1,"total_bytes":4096,
                "media_source_id":"ms_1","media_instance_id":"m1","ownership_status":"confirmed",
                "first_append_epoch_ms":10,"last_append_epoch_ms":10,"by_mime":{"audio/mp4":{"count":1,"bytes":4096}}
            }])
        );
        assert!(appends[1]["byte_length"].is_null());
        assert!(appends[1]["buffered_end"].is_null());
        assert!(appends[1]["media_instance_id"].is_null());
        assert!(appends[1]["session_id"].is_null());
        assert_eq!(appends[1]["media_source_id"], "ms_2");
        assert_eq!(appends[1]["ownership_status"], "unknown");
        assert_eq!(appends[1]["outcome_status"], "threw");
        assert_eq!(appends[1]["reason"], "QuotaExceededError");
        assert_eq!(events[0]["close_reason"], "end_of_stream_decode");
        assert_eq!(events[0]["end_reason"], "decode");
        assert!(events[1]["close_reason"].is_null());
        assert!(events[1]["end_reason"].is_null());
        assert_eq!(events[2]["mime"], "audio/mp4");
        assert_eq!(events[2]["ownership_status"], "inferred");
        assert_eq!(events[2]["session_id"], "s2");
        assert!(events[3]["recreation_reason"].is_null());
        assert_eq!(
            result["append_summary"]["by_mime"]["audio/mp4"]["count"],
            100
        );
        assert_eq!(result["buffer_appends_dropped"], 98);
        assert!(!result.to_string().contains("secret"));
        let mut trimmed = result;
        assert!(drop_media_pipeline_event(&mut trimmed));
        assert_eq!(trimmed["events"].as_array().unwrap().len(), 4);
        assert_eq!(trimmed["buffer_appends_dropped"], 99);
        assert_eq!(
            trimmed["dropped_range"],
            json!({"from_epoch_ms":11,"to_epoch_ms":11})
        );
    }

    #[cfg(feature = "zeus-qa-trace")]
    #[test]
    fn media_lifecycle_validates_states_and_rebuilds_the_diff() {
        let mut input = json!({
            "kind":"media_lifecycle","op":"reinit_src","status":"ok","epoch_ms":1007,"t_ms":7,
            "media_instance_id":"m1","media_source_id":"ms_2","previous_media_source_id":"ms_1",
            "playback_session_id":"s3","previous_session_id":"s3",
            "causal_certainty":"confirmed","causal_basis":"object_url_binding",
            "caller":"selectMedia:7:10","caller_source":"page_or_scriptlet",
            "caller_stack":[{"fn_name":"selectMedia","origin":"https://example.test","path":"/media.js",
                "line":7,"col":10,"script_origin_kind":"same_origin_page","role":"subject"}],
            "before_state":{"has_src":true,"src_kind":"blob","has_src_object":false,
                "media_source_id":"ms_1","ready_state":4,"network_state":2,"paused":false,
                "current_time_ms":1250.25,"playback_session_id":"s3","url":"https://host/path?token=secret"},
            "after_state":{"has_src":true,"src_kind":"blob","has_src_object":false,
                "media_source_id":"ms_2","ready_state":0,"network_state":2,"paused":false,
                "current_time_ms":1250.25,"playback_session_id":"s3"},
            "state_diff":{"raw":"secret","network_state":3},"error_name":"secret"
        });
        let output = media_pipeline(&json!({"events":[input]}), Some((7.0, 7.0)));
        let clean = &output["events"][0];
        assert_eq!(
            clean["state_diff"],
            json!({"media_source_id":"ms_2","ready_state":0})
        );
        assert_eq!(clean["before_state"]["current_time_ms"], 1250.25);
        for key in [
            "epoch_ms",
            "t_ms",
            "media_instance_id",
            "media_source_id",
            "previous_media_source_id",
            "playback_session_id",
            "previous_session_id",
            "causal_certainty",
            "causal_basis",
            "caller",
            "caller_source",
        ] {
            assert_eq!(clean[key], input[key]);
        }
        assert!(!clean.to_string().contains("secret"));
        assert_eq!(clean["caller_stack"], input["caller_stack"]);
        assert_eq!(
            clean["primary_caller"],
            json!({
                "fn_name":"selectMedia","origin":"https://example.test","path":"/media.js",
                "line":7,"col":10,"script_origin_kind":"same_origin_page"
            })
        );
        assert!(clean.get("error_name").is_none());

        input["op"] = json!("remove_source_buffer");
        input["source_buffer_id"] = json!("sb_6");
        input["status"] = json!("failed");
        input["caller"] = json!("https://host/path?token=secret:1:2");
        input["causal_basis"] = json!("secret");
        input["after_state"]["src_kind"] = json!("secret");
        input["after_state"]["network_state"] = json!(9);
        input["previous_session_id"] = json!("s-secret");
        let failed = media_pipeline_event(&input).unwrap();
        assert_eq!(failed["source_buffer_id"], "sb_6");
        assert_eq!(failed["error_name"], "UnknownError");
        assert_eq!(failed["causal_certainty"], "unknown");
        assert_eq!(failed["caller_source"], "unknown");
        assert!(failed["caller"].is_null());
        assert!(failed["causal_basis"].is_null());
        assert!(failed["previous_session_id"].is_null());
        assert!(failed["after_state"]["network_state"].is_null());
        assert!(failed["after_state"]["src_kind"].is_null());
        assert!(!failed.to_string().contains("secret"));
        input["op"] = json!("arbitrary_script");
        assert!(media_pipeline_event(&input).is_none());
    }

    #[test]
    fn media_pipeline_bounds_events_and_redacts_details() {
        let event = json!({
            "kind":"media_element","tag":"audio","ev":"error","t_ms":5,"epoch_ms":10,
            "error_code":3,"error_message":"PIPELINE_ERROR_DECODE: https://example.test/private"
        });
        let mse = json!({
            "kind":"mse","op":"addSourceBuffer","t_ms":6,"epoch_ms":11,
            "mime":"video/mp4; codecs=\"avc1.640028\"","ready_state":"open"
        });
        let mut events = vec![event; 120];
        events.push(mse);
        let mut result = media_pipeline(&json!({"events":events,"dropped":2}), None);
        assert_eq!(result["events"].as_array().unwrap().len(), 120);
        assert_eq!(result["dropped"], 3);
        assert_eq!(
            result["events"][0]["error_message"],
            "PIPELINE_ERROR_DECODE: [redacted]"
        );
        assert_eq!(
            result["events"][119]["mime"],
            r#"video/mp4; codecs="avc1.640028""#
        );
        assert!(drop_media_pipeline_event(&mut result));
        assert_eq!(result["dropped"], 4);
        assert_eq!(
            result["dropped_range"],
            json!({"from_epoch_ms":10,"to_epoch_ms":11})
        );
    }

    #[test]
    fn media_pipeline_projects_protected_rows_and_field_loss() {
        let mut events = vec![json!({
            "kind":"media_element","tag":"video","ev":"media_element_created","t_ms":0,"epoch_ms":1000
        })];
        events.extend((1..=120).map(|t| {
            json!({
                "kind":"media_element","tag":"video","ev":"playing","t_ms":t,"epoch_ms":1000+t
            })
        }));
        let mut result = media_pipeline(
            &json!({
                "events":events, "dropped":5, "dropped_events_count":4, "init_events_preserved":1,
                "truncated_fields_count":2, "omitted_fields":["primary_caller","untrusted","caller_stack"]
            }),
            None,
        );
        assert_eq!(result["events"].as_array().unwrap().len(), 121);
        assert_eq!(result["events"][0]["ev"], "media_element_created");
        assert_eq!(result["dropped_events_count"], 4);
        assert_eq!(result["init_events_preserved"], 1);
        assert_eq!(result["truncated_fields_count"], 2);
        assert_eq!(
            result["omitted_fields"],
            json!(["caller_stack", "primary_caller"])
        );
        assert!(drop_media_pipeline_event(&mut result));
        assert_eq!(result["dropped_events_count"], 5);
        assert_eq!(result["init_events_preserved"], 1);
    }

    #[test]
    fn youtube_timeline_preserves_epoch_ms() {
        let event = youtube_timeline_event(&json!({
            "kind":"ad_state", "t_ms":23, "epoch_ms":1_700_000_000_023u64,
            "ad_showing":true,"ad_interrupting":false
        }))
        .unwrap();
        assert_eq!(event["epoch_ms"], 1_700_000_000_023u64);
        assert_eq!(event["t_ms"], 23);
    }

    #[test]
    fn classify_media_query_keeps_only_structural_media_values() {
        let parse = |query: &str| {
            classify_diagnostic_query(
                &url::Url::parse(&format!("https://r1.googlevideo.com/videoplayback?{query}"))
                    .unwrap(),
            )
        };
        assert_eq!(
            parse(concat!(
                "mime=video%2Fmp4&itag=137&oad=1&ctier=L&source=youtube&c=WEB&dur=10.52",
                "&sig=secret&lsig=secret&pot=secret&token=secret&ip=1.2.3.4&cpn=secret"
            )),
            json!({
                "mime":"video/mp4","itag":"137","oad":"1","ctier":"L","source":"youtube",
                "c":"WEB","dur":"10.52","cpn_present":true,"media_role":"ad",
                "media_role_reason":"ad_query_signals","classification_basis":"url_query_heuristic","classification_status":"confirmed","confidence":"high","ad_signals":["oad","ctier=L"]
            })
        );
        assert_eq!(
            parse("mime=audio%2Fwebm&ctier=A")["classification_basis"],
            "url_query_heuristic"
        );
        assert_eq!(
            parse("mime=audio%2Fwebm&ctier=A")["media_role"],
            "main_audio"
        );
        assert_eq!(parse("mime=video%2Fwebm")["media_role"], "main_video");
        assert_eq!(parse("acont=1")["media_role"], "ad");
        assert_eq!(parse("ctier=L")["media_role"], "ad");
        assert_eq!(
            parse("oad=secret"),
            json!({"oad":null,"media_role":"ad","media_role_reason":"ad_query_signals","classification_basis":"url_query_heuristic","classification_status":"confirmed","confidence":"high","ad_signals":["oad"]})
        );
        assert_eq!(
            parse("mime=video%2Fwebm&ump=1")["media_role_reason"],
            "ump_multiplexed_without_ad_signals"
        );
        assert_eq!(
            parse("ump=1&adformat=secret&ad_type=&source=yt_promo"),
            json!({"ump":"1","adformat":true,"ad_type":true,"media_role":"ad",
                "media_role_reason":"ad_query_signals","classification_basis":"url_query_heuristic","classification_status":"confirmed","confidence":"high","ad_signals":["adformat","ad_type","source_ad"]})
        );
        assert_eq!(
            parse("mime=video%2Funlisted"),
            json!({"media_role":"main_video","media_role_reason":"video_mime_no_ad_signals","classification_basis":"url_query_heuristic","classification_status":"inferred","confidence":"medium","ad_signals":[]})
        );
        assert_eq!(parse("itag=140")["media_role"], "unknown");
        assert_eq!(
            parse(
                "cpn_present=1&sig=secret&mime=secret%2Fvideo&source=1.2.3.4&itag=1.2.3.4&c=secret"
            ),
            json!({"media_role":"unknown","media_role_reason":"insufficient_signals",
                "classification_basis":"url_query_heuristic","classification_status":"undetermined","confidence":"low","ad_signals":[]})
        );
    }

    #[test]
    fn scriptlet_execution_metadata_is_validated_at_the_native_boundary() {
        let row = scriptlet_trace_event(&json!({
            "scriptlet": "zephiumSetConstant", "phase": "invoked", "status": "applied",
            "execution_order": 12, "context_kind": "subframe", "rule_version": 42,
            "started_epoch_ms": 1000, "finished_epoch_ms": 1001, "duration_ms": 1,
        }))
        .unwrap();
        assert_eq!(row["execution_order"], 12);
        assert_eq!(row["context_kind"], "subframe");
        assert_eq!(row["rule_version"], 42);
        assert_eq!(row["started_epoch_ms"], 1000);
        assert_eq!(row["finished_epoch_ms"], 1001);
        assert_eq!(row["duration_ms"], 1);

        let installed = scriptlet_trace_event(&json!({
            "scriptlet": "fixture", "phase": "hook_installed", "status": "installed",
            "epoch_ms": 1764812345678.0, "t_ms": 678.0, "started_epoch_ms": 1764812345677.0,
            "finished_epoch_ms": 1764812345678.0, "duration_ms": 1.0,
        }))
        .unwrap();
        assert_eq!(installed["phase"], "hook_installed");
        assert_eq!(installed["status"], "installed");
        assert_eq!(installed["epoch_ms"], 1_764_812_345_678u64);
        assert_eq!(installed["t_ms"], 678);
        assert_eq!(installed["started_epoch_ms"], 1_764_812_345_677u64);
        assert_eq!(installed["finished_epoch_ms"], 1_764_812_345_678u64);
        assert_eq!(installed["duration_ms"], 1);

        let invalid = scriptlet_trace_event(&json!({
            "scriptlet": "prime", "phase": "invoked", "status": "not_executed",
            "execution_order": 0, "context_kind": "unknown?secret", "rule_version": 1_u64 << 53,
            "started_epoch_ms": -1, "finished_epoch_ms": "1000", "duration_ms": 0.5,
        }))
        .unwrap();
        assert_eq!(invalid["status"], "not_executed");
        assert_eq!(invalid["context_kind"], "unknown");
        for field in [
            "execution_order",
            "rule_version",
            "started_epoch_ms",
            "finished_epoch_ms",
            "duration_ms",
        ] {
            assert!(invalid[field].is_null(), "{field}");
        }
    }

    #[test]
    fn scriptlet_observability_and_aggregation_survive_normalization() {
        let partial = scriptlet_trace_event(&json!({
            "scriptlet":"fixture","phase":"handler_executed","status":"partial",
            "observation_scope":"async_return_value","observability_reason":"accessor_or_proxy_skipped",
            "arg_changed":false,"target_changed":"false","return_changed":null,
            "caller":"readPayload:12:7","caller_source":"page_or_scriptlet"
        }))
        .unwrap();
        assert_eq!(partial["status"], "partial");
        assert_eq!(partial["observation_scope"], "async_return_value");
        assert_eq!(partial["observability_reason"], "accessor_or_proxy_skipped");
        assert_eq!(partial["arg_changed"], false);
        assert!(partial["target_changed"].is_null());
        assert!(partial["return_changed"].is_null());
        assert_eq!(partial["caller"], "readPayload:12:7");
        assert_eq!(partial["caller_source"], "page_or_scriptlet");

        let unknown = scriptlet_trace_event(&json!({
            "scriptlet":"fixture","phase":"handler_executed","status":"unknown",
            "observation_scope":"unobservable","observability_reason":"async_promise_unobserved_non_interfering",
            "caller":"__qaRecord:10:2","caller_source":"observer_filtered_out",
            "repeat_count":0,"first_epoch_ms":100,"last_epoch_ms":99
        }))
        .unwrap();
        assert_eq!(unknown["status"], "unknown");
        assert_eq!(unknown["observation_certainty"], "unknown");
        assert!(unknown["return_changed"].is_null());
        assert_eq!(unknown["observation_scope"], "unobservable");
        assert_eq!(
            unknown["observability_reason"],
            "async_promise_unobserved_non_interfering"
        );
        assert_eq!(unknown["caller_source"], "observer_filtered_out");
        for key in ["caller", "repeat_count", "first_epoch_ms", "last_epoch_ms"] {
            assert!(unknown[key].is_null());
        }

        let mut routine = [scriptlet_trace_event(&json!({
            "scriptlet":"fixture","phase":"handler_executed","status":"no_change",
            "repeat_count":500,"first_epoch_ms":100,"last_epoch_ms":600,
            "request_url_hint":"https://example.test/api","request_id":"1.1"
        }))
        .unwrap()];
        correlate_scriptlet_trace_with_network(&mut routine, &[]);
        assert_eq!(routine[0]["repeat_count"], 500);
        assert_eq!(routine[0]["first_epoch_ms"], 100);
        assert_eq!(routine[0]["last_epoch_ms"], 600);
        assert_eq!(routine[0]["caller_source"], "unknown");
        assert_eq!(routine[0]["correlation_status"], "aggregated");
        assert!(routine[0]["request_id"].is_null());
    }

    #[test]
    fn scriptlet_observation_certainty_is_normalized_from_the_validated_status() {
        for (status, certainty) in [
            ("registered", "observed"),
            ("installed", "observed"),
            ("applied", "observed"),
            ("no_change", "observed"),
            ("failed", "observed"),
            ("skipped", "observed"),
            ("not_executed", "observed"),
            ("partial", "partial"),
            ("unknown", "unknown"),
        ] {
            for supplied in [json!(certainty), json!("forged"), Value::Null] {
                let row = scriptlet_trace_event(&json!({
                    "scriptlet":"fixture", "phase":"mutation", "status":status,
                    "observation_certainty":supplied,
                }))
                .unwrap();
                assert_eq!(row["observation_certainty"], certainty);
            }
        }
        let row = scriptlet_trace_event(&json!({
            "scriptlet":"fixture", "phase":"invoked", "observation_certainty":"observed",
        }))
        .unwrap();
        assert_eq!(row["observation_certainty"], "unknown");
    }

    #[test]
    fn scriptlet_observer_overhead_validates_the_complete_sample() {
        let valid = json!({"record_calls":512,"diff_calls":3,"wrapper_calls":5,"snapshot_calls":7,
            "aggregated_hits":510,"total_ms":2.125,"max_call_ms":0.625,
            "record_ms":0.5,"diff_ms":0.625,"wrapper_ms":0.75,"snapshot_ms":0.25});
        let mut with_extra = valid.clone();
        with_extra["extra"] = json!("discarded");
        assert_eq!(
            scriptlet_observer_overhead(&with_extra),
            Some(valid.clone())
        );
        assert!(scriptlet_observer_overhead(
            &json!({"record_calls":0,"diff_calls":0,"wrapper_calls":0,"snapshot_calls":0,
            "aggregated_hits":0,"total_ms":0,"max_call_ms":0,
            "record_ms":0,"diff_ms":0,"wrapper_ms":0,"snapshot_ms":0})
        )
        .is_some());
        assert!(scriptlet_observer_overhead(&Value::Null).is_none());
        for (key, value) in [
            ("record_calls", json!(0)),
            ("record_calls", json!(1_u64 << 53)),
            ("diff_calls", json!(-1)),
            ("diff_calls", json!(1.5)),
            ("aggregated_hits", json!("510")),
            ("total_ms", json!(-1)),
            ("total_ms", json!(f64::INFINITY)),
            ("max_call_ms", json!(2.5)),
            ("snapshot_calls", Value::Null),
            ("wrapper_calls", json!(-1)),
            ("record_ms", json!(0.625)),
            ("diff_ms", json!(-0.625)),
            ("wrapper_ms", json!("0.75")),
            ("snapshot_ms", Value::Null),
        ] {
            let mut invalid = valid.clone();
            invalid[key] = value;
            assert!(scriptlet_observer_overhead(&invalid).is_none(), "{key}");
        }
    }

    #[test]
    fn scriptlet_dropped_range_requires_a_nonempty_ordered_span() {
        let raw = json!({"from_epoch_ms":0,"to_epoch_ms":600,"extra":"ignored"});
        assert_eq!(
            scriptlet_trace_dropped_range(&raw, 10),
            json!({"from_epoch_ms":0,"to_epoch_ms":600})
        );
        assert!(scriptlet_trace_dropped_range(&raw, 0).is_null());
        assert!(scriptlet_trace_dropped_range(&Value::Null, 1).is_null());
        assert!(
            scriptlet_trace_dropped_range(&json!({"from_epoch_ms":600,"to_epoch_ms":0}), 1)
                .is_null()
        );
    }

    #[test]
    fn scriptlet_mutation_evidence_is_redacted_before_truncating() {
        let safe = "\u{754c}".repeat(120);
        let traced = scriptlet_trace_event(&json!({
            "scriptlet":"generic","phase":"mutation",
            "before_preview":format!("{safe} password=private"),
            "after_preview":format!("{safe}more"),
            "caller":"https://example.test/app.js?key=private",
        }))
        .unwrap();
        assert_eq!(traced["before_preview"], "[redacted]");
        assert_eq!(traced["after_preview"], safe);
        assert_eq!(traced["caller"], "[redacted]");
        let omitted =
            scriptlet_trace_event(&json!({"scriptlet":"generic","phase":"mutation"})).unwrap();
        assert!(omitted["before_preview"].is_null());
    }

    #[test]
    fn scriptlet_structured_diff_is_validated_redacted_and_bounded() {
        let mut diff = vec![
            json!({"path":"$.profile.authToken","op":"remove",
                "before":{"type":"string","len":7,"preview":"private","extra":"discarded"}}),
            json!({"path":"$.url","op":"add","before":{"type":"string","preview":"discarded"},
                "after":{"type":"string","preview":"https://user:pass@example.test/a"}}),
            json!({"path":"$.notes","op":"replace",
                "before":{"type":"null"},"after":{"type":"string","preview":"x".repeat(120)}}),
            json!({"path":"$.invalid","op":"copy","after":{"type":"string"}}),
        ];
        diff.extend((0..24).map(|_| {
            json!({"path":"x".repeat(140),"op":"add",
            "after":{"type":"number","preview":"1"}})
        }));
        let row = scriptlet_trace_event(&json!({
            "scriptlet":"example","phase":"mutation","status":"applied","diff":diff,
            "changed_count":28,"request_url_hint":"https://user:pass@example.test/token/private?q=1#x",
            "request_method":"m-search","request_id":"1.23","candidate_request_ids":["forged"],
        })).unwrap();
        let rows = row["diff"].as_array().unwrap();
        assert_eq!(rows.len(), 23);
        assert_eq!(
            rows[0],
            json!({"path":"$.profile.authToken","op":"remove",
            "before":{"type":"string","len":7,"preview":"[redacted]"},"after":null})
        );
        assert_eq!(
            rows[1],
            json!({"path":"$.url","op":"add","before":null,
            "after":{"type":"string","preview":"[redacted]"}})
        );
        assert_eq!(rows[2]["after"]["preview"], "x".repeat(80));
        assert_eq!(rows[3]["path"], "x".repeat(128));
        assert_eq!(row["diff_truncated"], true);
        assert_eq!(row["changed_count"], 28);
        assert_eq!(
            row["request_url_hint"],
            "https://example.test/token/[redacted]"
        );
        assert_eq!(row["request_method"], "M-SEARCH");
        assert_eq!(row["correlation_status"], "explicit");
        assert!(row["candidate_request_ids"].is_null());

        let secret_target = scriptlet_trace_event(&json!({
            "scriptlet":"example","phase":"mutation","target":"session",
            "diff":[{"path":"$","op":"add","after":{"type":"string","preview":"opaque"}}],
        }))
        .unwrap();
        assert_eq!(secret_target["diff"][0]["after"]["preview"], "[redacted]");

        let invalid = scriptlet_trace_event(&json!({
            "scriptlet":"example","phase":"mutation","changed_count":-1,
            "request_url_hint":"file:///private","request_method":"GÉT","request_id":"url?secret",
        }))
        .unwrap();
        for field in [
            "diff",
            "changed_count",
            "request_url_hint",
            "request_method",
            "request_id",
        ] {
            assert!(invalid[field].is_null(), "{field}");
        }
    }

    #[test]
    fn scriptlet_outcome_retains_explicit_status_and_derives_only_from_evidence() {
        for status in ["applied", "no_change", "failed", "skipped", "unknown"] {
            let row = scriptlet_trace_event(&json!({
                "scriptlet":"example","phase":"mutation","status":status,
            }))
            .unwrap();
            assert_eq!(row["status"], status);
        }
        for (phase, before, after, expected) in [
            ("applied", None, None, "unknown"),
            ("applied", Some("running"), Some("returned"), "applied"),
            ("error", None, None, "failed"),
            ("skipped", None, None, "skipped"),
            ("started", Some("not_run"), Some("started"), "unknown"),
            ("mutation", Some("a"), Some("b"), "applied"),
            ("mutation", Some("a"), Some("a"), "no_change"),
            (
                "mutation",
                Some("[redacted]"),
                Some("[redacted]"),
                "unknown",
            ),
            ("mutation", Some("a"), None, "unknown"),
            ("mutation", None, None, "unknown"),
        ] {
            let row = scriptlet_trace_event(&json!({
                "scriptlet":"example","phase":phase,"status":"success",
                "before_preview":before,"after_preview":after,
            }))
            .unwrap();
            assert_eq!(row["status"], expected);
        }
    }

    #[test]
    fn scriptlet_correlation_requires_matching_url_method_and_timing() {
        let mut responses = vec![
            json!({"request_id":"get","origin":"https://example.test","path":"/api","method":"GET",
                "started_epoch_ms":4000,"response_epoch_ms":4150,"finished_epoch_ms":4500}),
            json!({"request_id":"post","url":"https://example.test/api?private=1","method":"POST",
                "epoch_ms":4500}),
            json!({"request_id":"old","url":"https://example.test/api","method":"GET","epoch_ms":1499}),
            json!({"request_id":"other","url":"https://example.test/other","method":"GET","epoch_ms":3500}),
        ];
        responses.extend((0..7).map(|i| {
            json!({
                "request_id":format!("p{i}"),"url":"https://example.test/api",
                "method":"PATCH","epoch_ms":3500 + i,
            })
        }));
        let hint = "https://example.test/api";
        let mut events = [
            json!({"request_id":"direct","request_url_hint":hint,"epoch_ms":3500}),
            json!({"request_url_hint":hint,"request_method":"GET","epoch_ms":3500}),
            json!({"request_url_hint":hint,"request_method":"PATCH","epoch_ms":3501}),
            json!({"request_url_hint":hint,"request_method":"GET","epoch_ms":6501}),
            json!({"request_url_hint":hint,"request_method":"POST","epoch_ms":6500}),
            json!({"request_url_hint":hint,"request_method":"GET","epoch_ms":6500}),
            json!({"request_url_hint":hint,"request_method":"GET","epoch_ms":3499.5}),
            json!({"request_url_hint":hint}),
            json!({"epoch_ms":3500}),
        ];
        // Keep the old fallback response outside every GET test's timer window.
        responses[2]["epoch_ms"] = json!(1490);
        correlate_scriptlet_trace_with_network(&mut events, &responses);
        assert_eq!(events[0]["request_id"], "direct");
        assert_eq!(events[1]["request_id"], "get");
        assert_eq!(events[4]["request_id"], "post");
        assert_eq!(events[5]["request_id"], "get");
        assert!(events[2]["request_id"].is_null());
        assert_eq!(
            events[2]["candidate_request_ids"],
            json!(["p1", "p0", "p2", "p3", "p4", "p5"])
        );
        for (i, (event, status)) in events
            .iter()
            .zip([
                "explicit",
                "matched_unique",
                "ambiguous",
                "unmatched",
                "matched_unique",
                "matched_unique",
                "unmatched",
                "unmatched",
                "not_applicable",
            ])
            .enumerate()
        {
            assert_eq!(event["correlation_status"], status);
            if i != 2 {
                assert!(event["candidate_request_ids"].is_null());
            }
        }
    }

    #[test]
    fn youtube_timeline_is_shape_checked_redacted_and_bounded() {
        let mut events = vec![
            json!({"kind": "ad_state", "t_ms": 1, "ad_showing": true, "ad_interrupting": false});
            MAX_TIMELINE_EVENTS
        ];
        events.extend([
            json!({"kind": "ad_state", "t_ms": 2, "ad_showing": true, "ad_interrupting": "secret"}),
            json!({"kind": "media_events", "t_ms": 3, "ev": "playing", "rs": 5, "ns": 2, "ct": 1.0}),
            json!({"kind": "player_api", "t_ms": 4, "dur_ms": 1, "path": "/youtubei/v1/next?key=secret", "status": 200}),
            json!({"kind": "nav_start_ms", "t_ms": 5, "ev": "yt-navigate-start", "path": "/shorts/secret?key=secret", "extra": "secret"}),
            json!({"kind": "media_events", "t_ms": 6, "ev": "playing", "rs": 4, "ns": 2, "ct": 1.234}),
            json!({"kind": "ad_state", "t_ms": 7, "ad_showing": true, "ad_interrupting": false}),
            json!({"kind": "player_api", "t_ms": 8, "dur_ms": 12, "path": "/youtubei/v1/player", "status": null}),
        ]);
        let mut reply = json!({"result": {"value": {
            "origin_path": "https://www.youtube.com/watch",
            "title": "YouTube",
            "navigation": {},
            "media": [],
            "slow_resources": [],
            "youtube_timeline": events
        }}});
        let telemetry = read_reply(&reply.to_string()).unwrap();
        let timeline = telemetry["youtube_timeline"].as_array().unwrap();
        assert_eq!(timeline.len(), MAX_TIMELINE_EVENTS - 3);
        assert_eq!(
            &timeline[timeline.len() - 4..],
            &[
                json!({"kind": "nav_start_ms", "t_ms": 5, "ev": "yt-navigate-start", "path": "/[redacted]"}),
                json!({"kind": "media_events", "t_ms": 6, "ev": "playing", "rs": 4, "ns": 2, "ct": 1.23}),
                json!({"kind": "ad_state", "t_ms": 7, "ad_showing": true, "ad_interrupting": false}),
                json!({"kind": "player_api", "t_ms": 8, "dur_ms": 12, "path": "/youtubei/v1/player", "status": null}),
            ],
        );
        assert!(timeline[..timeline.len() - 4]
            .iter()
            .all(|event| event["t_ms"] == 1));
        assert!(serde_json::to_vec_pretty(&telemetry).unwrap().len() <= MAX_PRETTY_TELEMETRY_BYTES);
        assert!(!telemetry.to_string().contains("secret"));

        let mut events = vec![Value::Null; MAX_TIMELINE_EVENTS - 1];
        events.insert(0, timeline[0].clone());
        events.push(timeline.last().unwrap().clone());
        reply["result"]["value"]["youtube_timeline"] = json!(events);
        let telemetry = read_reply(&reply.to_string()).unwrap();
        assert_eq!(
            telemetry["youtube_timeline"],
            json!([timeline.last().unwrap()])
        );

        reply["result"]["value"]["origin_path"] = json!("https://www.youtube.com.example.test/");
        let telemetry = read_reply(&reply.to_string()).unwrap();
        assert_eq!(telemetry["youtube_timeline"], json!([]));

        reply["result"]["value"]["origin_path"] = json!("https://m.youtube.com/");
        reply["result"]["value"]["youtube_timeline"] = json!({"events": []});
        let telemetry = read_reply(&reply.to_string()).unwrap();
        assert_eq!(telemetry["youtube_timeline"], json!([]));
    }

    #[test]
    fn reply_is_shape_checked_redacted_and_bounded() {
        assert!(read_reply(r#"{"exceptionDetails":{},"result":{"value":{}}}"#).is_none());
        assert!(read_reply(r#"{"result":{"value":{"title":"incomplete"}}}"#).is_none());

        let resources = vec![
            json!({
                "path": format!("https://user:secret@example.test/{}?secret#secret", "x".repeat(480)),
                "initiator": "fetch",
                "duration_ms": 123.4,
                "transfer_size": 456,
                "status": 503,
                "unexpected": "secret"
            });
            21
        ];
        let mut reply = json!({"result": {"value": {
            "origin_path": "https://example.test/page?secret#secret",
            "title": "t".repeat(130),
            "navigation": {"ttfb_ms": 20},
            "media": [],
            "youtube": null,
            "slow_resources": resources
        }}});
        let telemetry = read_reply(&reply.to_string()).unwrap();
        assert_eq!(telemetry["origin_path"], "https://example.test/page");
        assert_eq!(telemetry["title"].as_str().unwrap().len(), 120);
        assert_eq!(telemetry["navigation"]["ttfb_ms"], 20);
        assert_eq!(telemetry["slow_resources"][0]["status"], 503);
        assert_eq!(telemetry["slow_resources"].as_array().unwrap().len(), 20);
        assert!(!telemetry.to_string().contains("secret"));

        reply["result"]["value"]["origin_path"] = json!("https://www.youtube.com/watch");
        reply["result"]["value"]["youtube_timeline"] = json!(vec![
            json!({"kind":"media_events","t_ms":20000,"ev":"loadedmetadata","rs":4,"ns":2,"ct":1.23});
            MAX_TIMELINE_EVENTS
        ]);
        let telemetry = read_reply(&reply.to_string()).unwrap();
        assert_eq!(
            telemetry["youtube_timeline"].as_array().unwrap().len(),
            MAX_TIMELINE_EVENTS
        );
        assert!(telemetry["slow_resources"].as_array().unwrap().len() < 20);
        assert!(serde_json::to_vec_pretty(&telemetry).unwrap().len() <= MAX_PRETTY_TELEMETRY_BYTES);
    }
}
