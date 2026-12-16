//! V1-ported non-intrusive page telemetry preload (verified by observer ON/OFF equivalence tests).

pub const YOUTUBE_TIMELINE_PRELOAD: &str = r#"(() => {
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
