#[cfg(all(target_os = "windows", feature = "zeus", feature = "zeus-qa-trace"))]
use std::fmt::Write as _;

use zephium_core::blocker::scriptlet_program_with_pauses;
#[cfg(all(target_os = "windows", feature = "zeus"))]
use zephium_core::blocker::BlockerSite;
use zephium_core::ids::ProfileId;

use super::EngineHost;

impl EngineHost {
    /// The profile's applied cosmetic policy and its paused-site preferences
    /// govern document-start scripts, including bundled Windows site adapters.
    /// None without an applied cosmetic policy or site preferences.
    pub(super) fn scriptlet_source(&self, profile: ProfileId) -> Option<String> {
        let applied = self
            .content_policies
            .get(&profile)
            .and_then(|policy| policy.applied.as_ref());
        #[cfg(all(target_os = "windows", feature = "zeus-qa-trace"))]
        let generation = applied.map_or(0, |policy| policy.generation.get());
        #[cfg(all(target_os = "windows", feature = "zeus-qa-trace"))]
        let (disable_all, disabled_names) =
            crate::platform::windows::scriptlet_override_for(profile);
        #[cfg(all(target_os = "windows", feature = "zeus-qa-trace"))]
        if disable_all {
            return Some(format!("try {{ window.__zeusQaScriptletTrace?.record({{scriptlet:'all',phase:'invoked',status:'not_executed',rule_version:{generation},reason:'qa_override_raw_or_disabled'}}); }} catch {{}}"));
        }
        let sites = self
            .blocker_sites
            .get(&profile)
            .and_then(|sites| sites.borrow().clone());
        #[cfg(all(target_os = "windows", feature = "zeus-qa-trace"))]
        {
            let state = if sites.is_none() {
                "site_settings_missing"
            } else if let Some(applied) = applied {
                match applied.cosmetics.as_ref() {
                    Some(cosmetics) if cosmetics.scriptlet_program().is_some() => "filter_program",
                    Some(_) => "no_filter_program",
                    None => "cosmetics_missing",
                }
            } else {
                "policy_missing"
            };
            use std::io::Write;
            let _ = writeln!(
                std::io::stderr().lock(),
                "zeus: blocker phase=scriptlet_source generation={generation} state={state}"
            );
        }
        let sites = sites?;
        let applied = applied?;
        let cosmetics = applied.cosmetics.as_ref()?;
        #[cfg(all(target_os = "windows", feature = "zeus"))]
        {
            let scriptlets = cosmetics.scriptlet_program();
            return bundled_scriptlet_source(
                Some(scriptlets.as_deref().unwrap_or("")),
                sites.paused_sites(),
                #[cfg(feature = "zeus-qa-trace")]
                &disabled_names,
                #[cfg(not(feature = "zeus-qa-trace"))]
                &[],
                #[cfg(feature = "zeus-qa-trace")]
                generation,
            );
        }
        #[cfg(not(all(target_os = "windows", feature = "zeus")))]
        {
            Some(scriptlet_program_with_pauses(
                &cosmetics.scriptlet_program()?,
                sites.paused_sites(),
            ))
        }
    }
}

/// Consume only the generated dispatch table. The blocker emits one
/// adblock-rust try/catch block per call, with all arguments JS-escaped on its
/// single call line. Keep the original program if that format ever changes.
#[cfg(all(target_os = "windows", feature = "zeus", feature = "zeus-qa-trace"))]
fn trace_filter_dispatch(program: &str) -> Option<String> {
    let (header, dispatch) = program.rsplit_once("\nconst runs = [")?;
    let (runs, tail) = dispatch.split_once("];\nruns[entry]();\n")?;
    if tail != "})();\n})();\n" {
        return None;
    }
    let runs = runs.strip_prefix("function () {\n")?.strip_suffix("\n}")?;
    let mut traced = format!("{header}\nconst runs = [");
    for (index, calls) in runs.split("\n},\nfunction () {\n").enumerate() {
        if index != 0 {
            traced.push_str(",\n");
        }
        traced.push_str("function __qaDispatch() {\n");
        let mut invocations = String::new();
        let mut registered = std::collections::BTreeSet::new();
        if !calls.is_empty() {
            traced.push_str("__qaFilterEntered = true;\n");
        }
        for block in calls.split_inclusive("\n} catch ( e ) { }") {
            let call = block
                .trim_start()
                .strip_prefix("try {\n")?
                .strip_suffix("\n} catch ( e ) { }")?;
            let (name, args) = call.split_once('(')?;
            let args = args.strip_suffix(')')?;
            let mut identifier = name.bytes();
            let start = |byte: u8| byte.is_ascii_alphabetic() || matches!(byte, b'_' | b'$');
            if !identifier.next().is_some_and(start)
                || !identifier.all(|byte| start(byte) || byte.is_ascii_digit())
                || args.contains('\n')
            {
                return None;
            }
            if registered.insert(name) {
                writeln!(traced, "__zt('{name}','registered');").ok()?;
            }
            let watched_key = if name == "zephiumSetConstant" {
                serde_json::Deserializer::from_str(args)
                    .into_iter::<String>()
                    .next()
                    .and_then(Result::ok)
                    .and_then(|chain| serde_json::to_string(chain.split('.').next()?).ok())
            } else {
                None
            };
            let key = watched_key.as_deref().unwrap_or("null");
            writeln!(
                invocations,
                "__qaInvoke('{name}', function __qaInvokeFilter() {{ return {call}; }}, {key});"
            )
            .ok()?;
        }
        traced.push_str(&invocations);
        traced.push('}');
    }
    traced.push_str("];\nruns[entry]();\n");
    traced.push_str(tail);
    Some(traced)
}

/// Built-in adapters share the existing scriptlet owner and the same
/// top-document paused-site gate. A profile with no cosmetic policy never
/// calls this function. None means disabled; Some("") permits the adapters
/// when a cosmetic policy contains no upstream filter scriptlet calls.
#[cfg(all(target_os = "windows", feature = "zeus"))]
fn bundled_scriptlet_source<'a>(
    filter_scriptlets: Option<&str>,
    paused_sites: impl IntoIterator<Item = &'a BlockerSite>,
    disabled_names: &[String],
    #[cfg(feature = "zeus-qa-trace")] generation: u64,
) -> Option<String> {
    let filter_scriptlets = filter_scriptlets?;
    {
        // Embedded in the engine crate so installed Zeus needs neither an
        // unpacked MV3 extension nor a mutable external source directory.
        const PRIME: &str = include_str!("native_site_adapters/prime.js");
        const ZETA: &str = include_str!("native_site_adapters/zeta.js");
        const TWITCH: &str = include_str!("native_site_adapters/twitch.js");
        const ABEMA: &str = include_str!("native_site_adapters/abema.js");
        const TVER: &str = include_str!("native_site_adapters/tver.js");
        const SPOTIFY: &str = include_str!("native_site_adapters/spotify.js");
        const YOUTUBE_MIDROLL: &str = include_str!("native_site_adapters/youtube-midroll.js");
        // WebView2 installs this on every document, including frames. Run the
        // adapters only in top-level HTTPS documents on the exact reviewed
        // hosts; Amazon also requires its /gp/video route.
        #[cfg(feature = "zeus-qa-trace")]
        let trace_fn = r#"const __qaRecord = (entry) => {
    try { window.__zeusQaScriptletTrace?.record({ ...entry, rule_version: __qaVersion }); } catch {}
};
const __qaAdapters = ['prime', 'zeta', 'twitch', 'abema', 'tver', 'spotify', 'youtube-midroll'];
const __qaVisited = new Set();
let __qaPastPause = false;
let __qaFilterEntered = false;
let __qaActive;
const __qaGuardExit = () => { if (__qaActive) __qaActive.guardExit = true; };
const __zt = (scriptlet, phase, reason) => {
    const status = phase === 'error' ? 'failed' : phase === 'skipped' ? 'skipped' : phase;
    __qaRecord({ scriptlet, phase, reason, target: scriptlet, op: 'register', status });
    if (phase === 'skipped') {
        __qaVisited.add(scriptlet);
        __qaRecord({ scriptlet, phase: 'invoked', status: 'not_executed', reason });
    }
};
const __qaNow = () => {
    try {
        return Math.round(performance.timeOrigin + performance.now());
    } catch {}
};
const __qaSlots = ['fetch', 'XMLHttpRequest', 'DOMParser', 'Audio', 'Worker', 'setTimeout',
    'setInterval', 'ytcfg', '__LiminalTverMainV0712',
    '__zeusMidrollFallbackV1'];
const __qaDescriptor = Object.getOwnPropertyDescriptor;
const __qaHasOwn = Object.hasOwn;
const __qaSame = Object.is;
const __qaApply = Reflect.apply;
const __qaDefine = Object.defineProperty;
const __qaGetPrototype = Object.getPrototypeOf;
const __qaPromiseConstructor = Promise;
const __qaPromise = __qaPromiseConstructor.prototype;
const __qaThen = __qaPromise.then;
const __qaSpecies = __qaDescriptor(__qaPromiseConstructor, Symbol.species)?.get;
const __qaParse = JSON.parse;
const __qaGetter = (prototype, name) => {
    try { return __qaDescriptor(prototype(), name)?.get; } catch {}
};
const __qaUrlHref = __qaGetter(() => URL.prototype, 'href');
const __qaResponseUrl = __qaGetter(() => Response.prototype, 'url');
const __qaRequestUrl = __qaGetter(() => Request.prototype, 'url');
const __qaRequestMethod = __qaGetter(() => Request.prototype, 'method');
const __qaXhrRequests = new WeakMap();
const __qaTrackedOpen = new WeakSet();
const __qaBodyMethods = ['json', 'text'];
const __qaHookTargets = () => [
    [JSON, 'parse', 'JSON.parse'], [JSON, 'stringify', 'JSON.stringify'],
    ...(typeof Response === 'function' ? __qaBodyMethods.map(key =>
        [Response.prototype, key, 'Response.prototype.' + key]) : []),
    ...(typeof XMLHttpRequest === 'function' ? ['open', 'send'].map(key =>
        [XMLHttpRequest.prototype, key, 'XMLHttpRequest.prototype.' + key]) : [])
];
const __qaRequestHint = (target, receiver, args) => {
    let url, method;
    if (target === 'fetch') {
        const [input, init] = args;
        if (typeof input === 'string') url = input;
        else {
            try {
                if (__qaRequestUrl) {
                    url = __qaApply(__qaRequestUrl, input, []);
                    if (init == null && __qaRequestMethod) method = __qaApply(__qaRequestMethod, input, []);
                }
            } catch {}
            if (url == null && __qaUrlHref) url = __qaApply(__qaUrlHref, input, []);
        }
        if (init != null) method = __qaDescriptor(init, 'method')?.value;
    } else if (target.startsWith('Response.prototype.')) {
        if (__qaResponseUrl) url = __qaApply(__qaResponseUrl, receiver, []);
    } else if (target === 'XMLHttpRequest.prototype.open') {
        [method, url] = args;
        if (typeof url !== 'string' && __qaUrlHref) url = __qaApply(__qaUrlHref, url, []);
    } else if (target === 'XMLHttpRequest.prototype.send') {
        return __qaXhrRequests.get(receiver);
    }
    if (typeof url !== 'string' || !url || url.length > 4096) return;
    const resolved = new URL(url, document.baseURI || location.href);
    const hint = window.__zeusQaScriptletTrace.requestUrlHint(resolved.href);
    if (hint) return { request_url_hint: hint, request_method: typeof method === 'string' ? method.slice(0, 17) : null };
};
const __qaTrackOpen = (receiver, hint) => {
    if (hint) __qaXhrRequests.set(receiver, hint);
    else __qaXhrRequests.delete(receiver);
};
const __qaEnsureXhrOpen = (prototype) => {
    const descriptor = __qaDescriptor(prototype, 'open');
    if (typeof descriptor?.value !== 'function' || __qaTrackedOpen.has(descriptor.value)) return;
    const proxy = new Proxy(descriptor.value, { apply(fn, receiver, args) {
        const result = __qaApply(fn, receiver, args);
        try { __qaTrackOpen(receiver, __qaRequestHint('XMLHttpRequest.prototype.open', receiver, args)); }
        catch { __qaXhrRequests.delete(receiver); }
        return result;
    } });
    __qaDefine(prototype, 'open', { ...descriptor, value: proxy });
    __qaTrackedOpen.add(proxy);
};
const __qaObservePromise = (promise, onFulfilled, onRejected) => {
    try {
        if (promise === null || typeof promise !== 'object'
            || __qaGetPrototype(promise) !== __qaPromise || __qaHasOwn(promise, 'constructor')
            || __qaDescriptor(__qaPromise, 'constructor')?.value !== __qaPromiseConstructor
            || __qaDescriptor(__qaPromiseConstructor, Symbol.species)?.get !== __qaSpecies) return false;
        __qaApply(__qaThen, promise, [onFulfilled, onRejected]);
        return true;
    } catch { return false; }
};
// Capture the already requested result of a delegated body read before the hook's
// continuation runs. Never read a body again or acquire its stream.
let __qaBodyCall;
const __qaBaselineHook = (owner, key, target, original, trace) => {
    if (!target.startsWith('Response.prototype.') || typeof original?.value !== 'function') return original;
    const value = new Proxy(original.value, { apply(fn, receiver, args) {
        const call = __qaBodyCall;
        const delegated = call?.target === target && call.receiver === receiver;
        if (delegated) call.delegations++;
        const result = __qaApply(fn, receiver, args);
        if (delegated && call.delegations === 1) __qaObservePromise(result, function __qaBaselineResolved(value) {
            try { call.baseline = trace.snapshotValue(value); call.identity = value; } catch {}
        }, function __qaBaselineRejected() {});
        return result;
    } });
    const descriptor = { ...original, value };
    __qaDefine(owner, key, descriptor);
    return descriptor;
};
const __qaObserveHook = (scriptlet, target, op, receiver, args, call) => {
    const started_epoch_ms = __qaNow();
    const trace = window.__zeusQaScriptletTrace;
    let hint, attribution, beforeArgs, beforeTarget, beforeReturn, arg, object;
    const parse = target === 'JSON.parse';
    const bodyCall = target.startsWith('Response.prototype.') ? { target, receiver, delegations: 0 } : undefined;
    const observeTarget = !parse && receiver !== window && receiver !== null && typeof receiver === 'object';
    if (!observeTarget && (op === 'get' || op === 'set')) object = { reason: 'uninspectable_target' };
    try { hint = __qaRequestHint(target, receiver, args); } catch {}
    try { attribution = trace.captureCaller(); } catch {}
    try {
        if (args.length) beforeArgs = trace.snapshotValue(args);
        if (observeTarget) beforeTarget = trace.snapshotValue(receiver, true);
        if (parse && typeof args[0] === 'string' && args[0].length <= 4096 && typeof args[1] !== 'function') {
            beforeReturn = trace.snapshotValue(__qaApply(__qaParse, JSON, [args[0]]));
        }
    } catch {}
    const __qaFinish = (failed, result, async = false) => {
        const finished_epoch_ms = __qaNow();
        try {
            let returned;
            if (!failed && op !== 'set') {
                const baseline = async && bodyCall?.delegations === 1 ? bodyCall.baseline : beforeReturn;
                const after = trace.snapshotValue(result);
                if (baseline) {
                    const replaced = async && bodyCall?.baseline === baseline && !__qaSame(bodyCall.identity, result);
                    returned = trace.compareSnapshots(baseline, after, 'return', replaced);
                    if (replaced && returned.changed_count) returned.reason ??= 'async_response_replaced';
                } else {
                    returned = { reason: after.reason ?? (async ? 'async_return_baseline_unavailable' : 'return_baseline_unavailable') };
                }
            }
            const scopes = ['argument', 'target_object', async ? 'async_return_value' : 'return_value'];
            const observations = [arg, object, returned];
            const changed = observations.map(item => item?.changed_count > 0 ? true
                : item?.comparable && !item.reason ? false : null);
            const observedScopes = scopes.filter((_, i) => changed[i] === true);
            const comparable = observations.some(item => item?.comparable);
            const reason = (returned?.reason !== 'async_response_replaced' ? returned?.reason : undefined)
                ?? arg?.reason ?? object?.reason;
            const changed_count = observations.reduce((sum, item) => sum + (item?.changed_count ?? 0), 0);
            const diff = observations.flatMap(item => item?.diff ?? []).slice(0, 24);
            const observed = observedScopes.length ? observedScopes : scopes.filter((_, i) => observations[i]?.comparable);
            const observation_scope = observed.length > 1 ? 'multiple' : observed[0] ?? 'unobservable';
            const status = failed ? 'failed' : changed_count ? 'applied'
                : comparable ? reason ? 'partial' : 'no_change' : 'unknown';
            __qaRecord({ scriptlet, phase: 'handler_executed', target, op, status, observation_scope,
                observability_reason: returned?.reason === 'async_response_replaced' && changed_count
                    ? returned.reason : reason ?? (failed ? 'hook_threw_or_rejected' : comparable ? undefined : 'uninspectable_value'),
                arg_changed: changed[0], target_changed: changed[1], return_changed: changed[2],
                diff, changed_count: comparable ? changed_count : null,
                diff_truncated: !!reason || changed_count > diff.length, ...hint, ...attribution,
                epoch_ms: started_epoch_ms, started_epoch_ms, finished_epoch_ms,
                duration_ms: started_epoch_ms == null || finished_epoch_ms == null
                    ? undefined : Math.max(0, finished_epoch_ms - started_epoch_ms) });
        } catch {}
    };
    let result, failed = false, thrown;
    const previous = __qaBodyCall;
    __qaBodyCall = bodyCall;
    try { result = call(); }
    catch (error) { failed = true; thrown = error; }
    finally { __qaBodyCall = previous; }
    try {
        if (args.length) arg = beforeArgs
            ? trace.compareSnapshots(beforeArgs, trace.snapshotValue(args), 'arg') : { reason: 'uninspectable_value' };
        if (observeTarget) object = beforeTarget
            ? trace.compareSnapshots(beforeTarget, trace.snapshotValue(receiver, true), 'target') : { reason: 'uninspectable_value' };
    } catch {}
    if (failed) { __qaFinish(true); throw thrown; }
    try {
        if (target === 'XMLHttpRequest.prototype.open') __qaTrackOpen(receiver, hint);
    } catch {}
    if (!__qaObservePromise(result, function __qaResolved(value) { __qaFinish(false, value, true); },
        function __qaRejected() { __qaFinish(true, undefined, true); })) __qaFinish(false, result);
    return result;
};
const __qaInstallHook = (scriptlet, owner, key, target, before, after, started_epoch_ms, finished_epoch_ms) => {
    if (!after) return false;
    const fields = ['value', 'get', 'set'].filter(field =>
        typeof after[field] === 'function' && after[field] !== before?.[field]);
    if (!fields.length) return false;
    __qaRecord({ scriptlet, phase: 'hook_installed', status: 'installed', target, op: 'install_hook',
        epoch_ms: finished_epoch_ms, started_epoch_ms, finished_epoch_ms });
    if (!after.configurable && !after.writable) return true;
    const wrapped = { ...after };
    for (const field of fields) {
        const op = field === 'value' ? 'call' : field;
        wrapped[field] = new Proxy(after[field], {
            apply(fn, receiver, args) {
                return __qaObserveHook(scriptlet, target, op, receiver, args, () => __qaApply(fn, receiver, args));
            },
            construct(fn, args, newTarget) {
                return __qaObserveHook(scriptlet, target, 'construct', undefined, args, () =>
                    Reflect.construct(fn, args, newTarget === wrapped[field] ? fn : newTarget));
            }
        });
    }
    try {
        __qaDefine(owner, key, wrapped);
        if (target === 'XMLHttpRequest.prototype.open') __qaTrackedOpen.add(wrapped.value);
        if (target === 'XMLHttpRequest.prototype.send') __qaEnsureXhrOpen(owner);
    } catch {}
    return true;
};
const __qaInvoke = (scriptlet, fn, key, generic = true) => {
    __qaVisited.add(scriptlet);
    const run = { scriptlet, changed: false };
    const previous = __qaActive;
    __qaActive = run;
    let slots, before, observe;
    const originals = new Map();
    try {
        observe = !!window.__zeusQaScriptletTrace;
        if (observe) {
            slots = __qaSlots.map(key => [window, key, key]);
            if (key && !__qaSlots.includes(key)) slots.push([window, key, 'window.' + key]);
            if (generic) slots.push(...__qaHookTargets());
            before = slots.map(([owner, key, target], index) => {
                const original = __qaDescriptor(owner, key);
                if (!generic) return original;
                try {
                    const descriptor = __qaBaselineHook(owner, key, target, original, window.__zeusQaScriptletTrace);
                    if (descriptor !== original) originals.set(index, { original, wrapped: descriptor.value });
                    return descriptor;
                } catch { return original; }
            });
        }
    } catch {}
    const started_epoch_ms = observe ? __qaNow() : undefined;
    let failed = false;
    try { return fn(); }
    catch { failed = true; }
    finally {
        const finished_epoch_ms = observe ? __qaNow() : undefined;
        try {
            if (before) for (let i = 0; i < slots.length; i++) {
                const [owner, key, target] = slots[i];
                const a = before[i], b = __qaDescriptor(owner, key);
                if ((!a && !b) || (a && b && ['configurable', 'enumerable', 'writable', 'value', 'get', 'set']
                    .every(field => __qaHasOwn(a, field) === __qaHasOwn(b, field) &&
                        (!__qaHasOwn(a, field) || __qaSame(a[field], b[field]))))) continue;
                run.changed = true;
                if (generic && __qaInstallHook(scriptlet, owner, key, target, a, b,
                    started_epoch_ms, finished_epoch_ms)) continue;
                __qaRecord({ scriptlet, phase: 'mutation', status: 'applied', target,
                    op: !a ? 'add' : !b ? 'remove' : 'replace', changed_count: 1,
                    reason: 'own_property_descriptor_changed' });
            }
        } catch { before = undefined; }
        finally {
            for (const [index, { original, wrapped }] of originals) {
                try {
                    const [owner, key] = slots[index];
                    const descriptor = __qaDescriptor(owner, key);
                    if (descriptor?.value === wrapped) __qaDefine(owner, key, { ...descriptor, value: original.value });
                } catch {}
            }
        }
        __qaActive = previous;
        if (run.guardExit) __qaRecord({
            scriptlet, phase: 'invoked', status: 'not_executed', reason: 'adapter_entry_guard'
        });
        else __qaRecord({
            scriptlet, phase: 'invoked', status: failed ? 'failed' : run.changed ? 'applied' : before ? 'no_change' : 'unknown',
            reason: failed ? 'execution_failed' : !run.changed && before ? 'no_observed_sync_mutation' : undefined,
            started_epoch_ms, finished_epoch_ms,
            duration_ms: started_epoch_ms == null || finished_epoch_ms == null
                ? undefined : Math.max(0, finished_epoch_ms - started_epoch_ms)
        });
    }
};
const __ztMutation = (scriptlet, target, op, before_preview, after_preview, meta = undefined) => {
    try {
        let details;
        if (meta && typeof meta === 'object') {
            const { status, diff, diff_truncated, changed_count, request_url_hint, request_method, request_id, reason } = meta;
            details = { status, diff, diff_truncated, changed_count, request_url_hint, request_method, request_id, reason };
        } else if (meta === undefined && before_preview !== undefined && after_preview !== undefined) {
            const changed = before_preview !== after_preview;
            details = {
                status: changed ? 'applied' : 'no_change',
                diff: changed ? [{
                    path: target, op: 'replace',
                    before: { type: 'preview', preview: before_preview },
                    after: { type: 'preview', preview: after_preview }
                }] : [],
                diff_truncated: false, changed_count: Number(changed)
            };
        }
        if (__qaActive?.scriptlet === scriptlet && details?.status === 'applied') __qaActive.changed = true;
        __qaRecord({
            scriptlet, phase: 'mutation', target, op, before_preview, after_preview, ...details
        });
    } catch {}
};
"#;
        #[cfg(not(feature = "zeus-qa-trace"))]
        let trace_fn = "const __zt = () => {}; const __ztMutation = null;\n";
        let skipped = |name| format!("__zt('{name}','skipped','qa_override_disabled');");
        let disabled = |name: &str| disabled_names.iter().any(|entry| entry == name);
        let adapter = |name, source: &str| {
            if disabled(name) {
                skipped(name)
            } else {
                // These two adapters have stricter early exits inside their own entry
                // point. Record the actual branch without duplicating its predicate.
                #[cfg(feature = "zeus-qa-trace")]
                let source = match name {
                    "twitch" => source.replacen(
                        "typeof window.Blob !== 'function') return;",
                        "typeof window.Blob !== 'function') { __qaGuardExit(); return; }",
                        1,
                    ),
                    "youtube-midroll" => source.replacen(
                        "location.hostname !== \"www.youtube.com\") return;",
                        "location.hostname !== \"www.youtube.com\") { __qaGuardExit(); return; }",
                        1,
                    ),
                    _ => source.to_owned(),
                };
                format!("__run('{name}', () => {{\n{source}\n}});")
            }
        };
        let filter = if disabled("filter_scriptlets") {
            skipped("filter_scriptlets")
        } else {
            #[cfg(feature = "zeus-qa-trace")]
            {
                let filter = if filter_scriptlets.is_empty() {
                    String::new()
                } else {
                    trace_filter_dispatch(filter_scriptlets).unwrap_or_else(|| {
                        format!(
                            "__qaFilterEntered = true;\n{filter_scriptlets}\n__qaRecord({{scriptlet:'filter_scriptlets', phase:'invoked', status:'unknown', reason:'unrecognized_dispatch'}});"
                        )
                    })
                };
                format!("try {{\n{filter}\n}} catch {{ __zt('filter_scriptlets','error','execution_failed'); }}")
            }
            #[cfg(not(feature = "zeus-qa-trace"))]
            format!(
                "__zt('filter_scriptlets','started');
try {{
{filter_scriptlets}
__zt('filter_scriptlets','applied');
}} catch {{ __zt('filter_scriptlets','error', 'execution_failed'); }}"
            )
        };
        #[cfg(feature = "zeus-qa-trace")]
        let prelude = "__qaPastPause = true;";
        #[cfg(not(feature = "zeus-qa-trace"))]
        let prelude = trace_fn;
        #[cfg(feature = "zeus-qa-trace")]
        let runner = "const __run = (name, fn) => __qaInvoke(name, fn, undefined, false);";
        #[cfg(not(feature = "zeus-qa-trace"))]
        let runner = "const __run = (name, fn) => { __zt(name,'started'); try { fn(); __zt(name,'applied'); } catch { __zt(name,'error', 'execution_failed'); } };";
        let program = format!(
            "{prelude}{filter}
(()=>{{
  'use strict';
  if (window.top !== window || location.protocol !== 'https:') return;
  const host = location.hostname.toLowerCase().replace(/\\.$/, '');
  const path = location.pathname;
  {runner}
  if (host === 'www.primevideo.com' ||
      ((host === 'www.amazon.co.jp' || host === 'www.amazon.com') &&
       (path === '/gp/video' || path.startsWith('/gp/video/')))) {{
    {prime}
  }} else if (host === 'zeta-ai.io') {{
    {zeta}
  }} else if (host === 'www.twitch.tv') {{
    {twitch}
  }} else if (host === 'abema.tv' || host.endsWith('.abema.tv')) {{
    {abema}
  }} else if (host === 'tver.jp') {{
    {tver}
  }} else if (host === 'open.spotify.com') {{
    {spotify}
  }} else if (host === 'www.youtube.com') {{
    {youtube_midroll}
  }}
}})();
",
            prime = adapter("prime", PRIME),
            zeta = adapter("zeta", ZETA),
            twitch = adapter("twitch", TWITCH),
            abema = adapter("abema", ABEMA),
            tver = adapter("tver", TVER),
            spotify = adapter("spotify", SPOTIFY),
            youtube_midroll = adapter("youtube-midroll", YOUTUBE_MIDROLL),
        );
        let program = scriptlet_program_with_pauses(&program, paused_sites);
        #[cfg(feature = "zeus-qa-trace")]
        let program = format!(
            "(function __qaProgram() {{
const __qaVersion = {generation};
{trace_fn}
for (const name of __qaAdapters) __zt(name,'registered');
__zt('filter_scriptlets','registered');
{program}
for (const scriptlet of __qaAdapters) {{
    if (!__qaVisited.has(scriptlet)) __qaRecord({{
        scriptlet, phase:'invoked', status:'not_executed',
        reason: __qaPastPause ? 'host_or_route_guard' : 'pause_gate'
    }});
}}
if (!__qaFilterEntered && !__qaVisited.has('filter_scriptlets')) __qaRecord({{
    scriptlet:'filter_scriptlets', phase:'invoked', status:'not_executed',
    reason: !__qaPastPause ? 'pause_gate' : {filter_reason}
}});
}})();
",
            filter_reason = if filter_scriptlets.is_empty() {
                "'no_filter_program'"
            } else {
                "'no_matching_filter_calls'"
            },
        );
        Some(program)
    }
}

#[cfg(all(test, target_os = "windows", feature = "zeus"))]
mod tests {
    use super::*;

    fn bundle<'a>(
        filter: Option<&str>,
        paused: impl IntoIterator<Item = &'a BlockerSite>,
        disabled: &[String],
    ) -> Option<String> {
        bundled_scriptlet_source(
            filter,
            paused,
            disabled,
            #[cfg(feature = "zeus-qa-trace")]
            42,
        )
    }

    #[test]
    fn native_adapters_are_in_the_existing_pause_wrapper() {
        let site = BlockerSite::try_from("www.primevideo.com".to_owned()).unwrap();
        let source = bundle(Some("filterScriptlet();"), [&site], &[]).unwrap();
        assert!(source.contains(r#"new Set(["www.primevideo.com"])"#));
        assert!(source.find("new Set(").unwrap() < source.find("filterScriptlet();").unwrap());
        assert!(source.find("new Set(").unwrap() < source.find("const host =").unwrap());
        assert!(source.contains("host === 'zeta-ai.io'"));
        assert!(source.contains("host === 'www.twitch.tv'"));
        assert!(source.contains("host === 'abema.tv'"));
        assert!(source.contains("host.endsWith('.abema.tv')"));
        assert!(source.contains("host === 'tver.jp'"));
        assert!(source.contains("host === 'www.youtube.com'"));
        assert!(source.contains("path.startsWith('/gp/video/')"));
        assert!(!source.contains("chrome.runtime"));
        assert!(!source.contains("chrome.storage"));
    }

    #[test]
    fn spotify_adapter_shares_the_site_pause_gate() {
        let site = BlockerSite::try_from("open.spotify.com".to_owned()).unwrap();
        let source = bundle(Some(""), [&site], &[]).unwrap();
        let pause = source.find(r#"new Set(["open.spotify.com"])"#).unwrap();
        let route = source.find("host === 'open.spotify.com'").unwrap();
        let adapter = source.find("__run('spotify',").unwrap();
        assert!(pause < route && route < adapter);
    }

    #[cfg(feature = "zeus-qa-trace")]
    #[test]
    fn spotify_adapter_is_omitted_by_the_named_qa_override() {
        let source = bundle(Some(""), [], &["spotify".into()]).unwrap();
        assert!(source.contains("host === 'open.spotify.com'"));
        assert!(!source.contains("__run('spotify',"));
        assert!(!source.contains("now-playing-widget"));
        assert!(source.contains("__zt('spotify','skipped','qa_override_disabled')"));
        assert!(source.contains("__run('prime',"));
    }

    #[cfg(feature = "zeus-qa-trace")]
    #[test]
    fn disabled_blocks_are_omitted_and_traced() {
        let source = bundle(
            Some("filterScriptlet();"),
            [],
            &["filter_scriptlets".into(), "youtube-midroll".into()],
        )
        .unwrap();
        assert!(!source.contains("filterScriptlet();"));
        assert!(!source.contains("__run('youtube-midroll'"));
        assert!(source.contains("__run('prime'"));
        for name in ["filter_scriptlets", "youtube-midroll"] {
            assert!(source.contains(&format!("__zt('{name}','skipped','qa_override_disabled')")));
        }
    }

    #[cfg(feature = "zeus-qa-trace")]
    #[test]
    fn generated_source_traces_scriptlet_mutations() {
        let source = bundle(Some(""), [], &[]).unwrap();
        assert!(source.contains("phase: 'mutation', target, op, before_preview, after_preview"));
        assert!(
            source.contains(r#"traceMutation?.("prime","ads","prune","own property","absent")"#)
        );
        assert!(source.contains(r#"traceMutation?.("prime","MPD.Period","prune","#));
    }

    #[cfg(feature = "zeus-qa-trace")]
    #[test]
    fn real_filter_scriptlet_dispatch_records_execution_in_a_js_vm() {
        let policy = zephium_blocker::CosmeticPolicy::compile([concat!(
            "www.amazon.com##+js(set, qaApplied, true)\n",
            "www.amazon.com##+js(set, qaFailed.child, true)\n",
            "www.amazon.com##+js(set, qaUnchanged, true)\n",
            "example.test##+js(set, qaOther, true)\n",
        )])
        .unwrap();
        let filter = policy.scriptlet_program().unwrap();
        assert!(trace_filter_dispatch(filter).is_some());
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("generated-scriptlets.js");
        let original = temp.path().join("original-scriptlets.js");
        let paused = temp.path().join("paused-scriptlets.js");
        let site = BlockerSite::try_from("www.amazon.com".to_owned()).unwrap();
        std::fs::write(&source, bundle(Some(filter), [], &[]).unwrap()).unwrap();
        std::fs::write(&original, filter).unwrap();
        std::fs::write(&paused, bundle(Some(filter), [&site], &[]).unwrap()).unwrap();
        let output = std::process::Command::new("node")
            .arg("--test")
            .arg(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/src/platform/windows/zeus_developer_telemetry.test.cjs"
            ))
            .env("ZEUS_TEST_GENERATED_SCRIPTLETS", source)
            .env("ZEUS_TEST_ORIGINAL_SCRIPTLETS", original)
            .env("ZEUS_TEST_PAUSED_SCRIPTLETS", paused)
            .output()
            .expect("Node is required for the generated scriptlet VM test");
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[test]
    fn source_without_filter_scriptlets_still_has_native_adapters() {
        assert!(bundle(None, [], &[]).is_none());
        let source = bundle(Some(""), [], &[]).unwrap();
        assert!(source.contains("host === 'www.primevideo.com'"));
        assert!(source.contains("host === 'zeta-ai.io'"));
        assert!(source.contains("host === 'www.twitch.tv'"));
        assert!(source.contains("host === 'abema.tv'"));
        assert!(source.contains("host.endsWith('.abema.tv')"));
        assert!(source.contains("host === 'tver.jp'"));
        assert!(source.contains("host === 'www.youtube.com'"));
        assert!(source.contains("window.top !== window"));
        assert!(source.contains("location.protocol !== 'https:'"));
    }
}
