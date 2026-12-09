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

#[cfg(all(target_os = "windows", feature = "zeus", feature = "zeus-qa-trace"))]
fn canonical_scriptlet_key(name: &str) -> String {
    name.chars()
        .filter(|&ch| !matches!(ch, '-' | '_'))
        .map(|ch| ch.to_ascii_lowercase())
        .collect()
}

/// Consume only the generated dispatch table. The blocker emits one
/// adblock-rust try/catch block per call, with all arguments JS-escaped on its
/// single call line. Keep the original program if that format ever changes.
#[cfg(all(target_os = "windows", feature = "zeus", feature = "zeus-qa-trace"))]
fn trace_filter_dispatch(program: &str, disabled_names: &[String]) -> Option<String> {
    let (header, dispatch) = program.rsplit_once("\nconst runs = [")?;
    let (runs, tail) = dispatch.split_once("];\nruns[entry]();\n")?;
    if tail != "})();\n})();\n" {
        return None;
    }
    let runs = runs.strip_prefix("function () {\n")?.strip_suffix("\n}")?;
    let disabled_keys: Vec<_> = disabled_names
        .iter()
        .map(|name| canonical_scriptlet_key(name))
        .collect();
    let mut traced = format!("{header}\nconst runs = [");
    for (index, calls) in runs.split("\n},\nfunction () {\n").enumerate() {
        if index != 0 {
            traced.push_str(",\n");
        }
        traced.push_str("function __qaDispatch() {\n");
        let mut invocations = String::new();
        let mut registered = std::collections::BTreeSet::new();
        let mut seen_calls = std::collections::BTreeSet::new();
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
            if !seen_calls.insert(call) {
                continue;
            }
            if registered.insert(name) {
                writeln!(traced, "__zt('{name}','registered');").ok()?;
            }
            if !disabled_keys.is_empty() && disabled_keys.contains(&canonical_scriptlet_key(name)) {
                writeln!(
                    invocations,
                    "__qaRecord({{ scriptlet: '{name}', phase: 'skipped_by_override', status: 'skipped', reason: 'disabled_scriptlets_override' }});"
                )
                .ok()?;
                continue;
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
                "try {{ __qaInvoke('{name}', function __qaInvokeFilter() {{ return {call}; }}, {key}); }} catch {{}}"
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
        const CHATGPT_PERF: &str = include_str!("native_site_adapters/chatgpt-perf.js");
        const YOUTUBE_MIDROLL: &str = include_str!("native_site_adapters/youtube-midroll.js");
        const YOUTUBE_PREWARM: &str = include_str!("native_site_adapters/youtube-prewarm.js");
        // WebView2 installs this on every document, including frames. Run the
        // adapters only in top-level HTTPS documents on the exact reviewed
        // hosts. Prime checks the current Amazon route at runtime.
        #[cfg(feature = "zeus-qa-trace")]
        let trace_fn = r#"const __qaTrace = window.__zeusQaScriptletTrace;
const __qaMeasure = (fn) => __qaTrace ? __qaTrace.measure('wrapper', fn) : fn();
const __qaRecord = (entry) => {
    try { __qaTrace?.record(entry, __qaVersion); } catch {}
};
const __qaAdapters = ['prime', 'zeta', 'twitch', 'abema', 'tver', 'spotify', 'youtube-midroll', 'youtube-prewarm', 'chatgpt-perf'];
const __qaVisited = { __proto__: null };
let __qaPastPause = false;
let __qaFilterEntered = false;
let __qaActive;
const __qaGuardExit = () => { if (__qaActive) __qaActive.guardExit = true; };
const __zt = (scriptlet, phase, reason) => {
    const status = phase === 'error' ? 'failed' : phase === 'skipped' ? 'skipped' : phase;
    __qaRecord({ scriptlet, phase, reason, target: scriptlet, op: 'register', status });
    if (phase === 'skipped') {
        __qaVisited[scriptlet] = true;
        __qaRecord({ scriptlet, phase: 'invoked', status: 'not_executed', reason });
    }
};
const __qaSlots = ['fetch', 'XMLHttpRequest', 'DOMParser', 'Audio', 'Worker', 'setTimeout',
    'setInterval', 'ytcfg', '__LiminalTverMainV0712',
    '__zeusMidrollFallbackV1'];
const __qaBuiltins = __qaTrace?.hookIntrinsics;
const __qaDescriptor = __qaBuiltins?.descriptor;
const __qaHasOwn = __qaBuiltins?.hasOwn;
const __qaSame = __qaBuiltins?.same;
const __qaHookFields = ['value', 'get', 'set'];
const __qaDescriptorFields = ['configurable', 'enumerable', 'writable', 'value', 'get', 'set'];
const __qaDescribeHook = (scriptlet, target, before, after, started_epoch_ms, finished_epoch_ms) => {
    if (!after || !__qaBuiltins.some(__qaHookFields, field =>
        __qaHasOwn(after, field) && typeof after[field] === 'function' &&
        (!before || !__qaHasOwn(before, field) || after[field] !== before[field]))) return false;
    // Replacing even a configurable function changes aliases and strict identity.
    __qaRecord({ scriptlet, phase: 'hook_installed', status: 'installed', target, op: 'install_hook',
        observation_scope: 'unobservable',
        observability_reason: after.configurable ? 'hook_identity_preserved' : 'non_configurable_hook',
        epoch_ms: finished_epoch_ms, started_epoch_ms, finished_epoch_ms });
    return true;
};
const __qaInvoke = (scriptlet, fn, key, generic = true) => __qaMeasure(() => {
    __qaVisited[scriptlet] = true;
    const run = { scriptlet, changed: false };
    const previous = __qaActive;
    __qaActive = run;
    let slots, before;
    try {
        if (__qaTrace) {
            slots = __qaBuiltins.map(__qaSlots, key => [window, key, key]);
            if (key && !__qaBuiltins.includes(__qaSlots, key))
                __qaBuiltins.push(slots, [window, key, 'window.' + key]);
            if (generic) slots = __qaBuiltins.concat(slots, __qaTrace.hookTargets());
            before = __qaBuiltins.map(slots, slot => __qaDescriptor(slot[0], slot[1]));
        }
    } catch {}
    const started_epoch_ms = __qaTrace?.now();
    let failed = false;
    try {
        const result = __qaTrace ? __qaTrace.delegate(fn, undefined, []) : fn();
        if (__qaTrace && result !== null && (typeof result === 'object' || typeof result === 'function')) {
            // An opaque return may be a Promise or a Proxy. Even brand probing
            // or attaching a rejection handler can affect the page.
            __qaRecord({ scriptlet, phase: 'handler_executed', target: scriptlet, op: 'call',
                status: 'unknown', observation_scope: 'unobservable',
                observability_reason: 'async_promise_unobserved_non_interfering',
                started_epoch_ms, finished_epoch_ms: __qaTrace.now() });
        }
        return result;
    } catch (error) { failed = true; throw error; }
    finally {
        const finished_epoch_ms = __qaTrace?.now();
        try {
            if (before) for (let i = 0; i < slots.length; i++) {
                const slot = slots[i], owner = slot[0], key = slot[1], target = slot[2];
                const a = before[i], b = __qaDescriptor(owner, key);
                if ((!a && !b) || (a && b && __qaBuiltins.every(__qaDescriptorFields, field => __qaHasOwn(a, field) === __qaHasOwn(b, field) &&
                        (!__qaHasOwn(a, field) || __qaSame(a[field], b[field]))))) continue;
                run.changed = true;
                if (generic && __qaDescribeHook(scriptlet, target, a, b,
                    started_epoch_ms, finished_epoch_ms)) continue;
                __qaRecord({ scriptlet, phase: 'mutation', status: 'applied', target,
                    op: !a ? 'add' : !b ? 'remove' : 'replace', changed_count: 1,
                    reason: 'own_property_descriptor_changed' });
            }
        } catch { before = undefined; }
        __qaActive = previous;
        if (run.guardExit) __qaRecord({
            scriptlet, phase: 'invoked', status: 'not_executed', reason: 'adapter_entry_guard'
        });
        else __qaRecord({
            scriptlet, phase: 'invoked', status: failed ? 'failed' : run.changed ? 'applied' : before ? 'no_change' : 'unknown',
            reason: failed ? 'execution_failed' : !run.changed && before ? 'no_observed_sync_mutation' : undefined,
            started_epoch_ms, finished_epoch_ms,
            duration_ms: started_epoch_ms == null || finished_epoch_ms == null
                ? undefined : __qaBuiltins.max(0, finished_epoch_ms - started_epoch_ms)
        });
    }
});
const __ztMutation = (scriptlet, target, op, before_preview, after_preview, meta = undefined) => __qaMeasure(() => {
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
                diff_truncated: false, changed_count: +changed
            };
        }
        if (__qaActive?.scriptlet === scriptlet && details?.status === 'applied') __qaActive.changed = true;
        __qaRecord({
            scriptlet, phase: 'mutation', target, op, before_preview, after_preview, ...details
        });
    } catch {}
});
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
                    trace_filter_dispatch(filter_scriptlets, disabled_names).unwrap_or_else(|| {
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
        let runner = "const __run = (name, fn) => { try { __qaInvoke(name, fn, undefined, false); } catch {} };";
        #[cfg(not(feature = "zeus-qa-trace"))]
        let runner = "const __run = (name, fn) => { __zt(name,'started'); try { fn(); __zt(name,'applied'); } catch { __zt(name,'error', 'execution_failed'); } };";
        let program = format!(
            "{prelude}{filter}
(()=>{{
  'use strict';
  if (window.top !== window || location.protocol !== 'https:') return;
  const host = location.hostname.toLowerCase().replace(/\\.$/, '');
  {runner}
  if (host === 'www.primevideo.com' || host === 'primevideo.com' || /^www\\.amazon\\.(com|co\\.jp|co\\.uk|de|fr|it|es|ca|com\\.au|in|com\\.br|com\\.mx|nl|se|pl|sg)$/.test(host)) {{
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
    {youtube_prewarm}
  }} else if (host === 'chatgpt.com') {{
    {chatgpt_perf}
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
            youtube_prewarm = adapter("youtube-prewarm", YOUTUBE_PREWARM),
            chatgpt_perf = adapter("chatgpt-perf", CHATGPT_PERF),
        );
        let program = scriptlet_program_with_pauses(&program, paused_sites);
        #[cfg(feature = "zeus-qa-trace")]
        let program = format!(
            "(function __qaProgram() {{
const __qaVersion = {generation};
{trace_fn}
for (let i = 0; i < __qaAdapters.length; i++) __zt(__qaAdapters[i],'registered');
__zt('filter_scriptlets','registered');
{program}
for (let i = 0; i < __qaAdapters.length; i++) {{
    const scriptlet = __qaAdapters[i];
    if (!__qaVisited[scriptlet]) __qaRecord({{
        scriptlet, phase:'invoked', status:'not_executed',
        reason: __qaPastPause ? 'host_or_route_guard' : 'pause_gate'
    }});
}}
if (!__qaFilterEntered && !__qaVisited.filter_scriptlets) __qaRecord({{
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
        assert!(source.contains(r#"path==="/gp/video"||path.startsWith("/gp/video/")"#));
        assert!(!source.contains("chrome.runtime"));
        assert!(!source.contains("chrome.storage"));
    }

    #[test]
    fn prime_dispatch_and_route_guard_cover_regional_hosts() {
        let source = bundle(Some(""), [], &[]).unwrap();
        let path = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(path.path(), source).unwrap();
        let output = std::process::Command::new("node")
            .args([
                "-e",
                r#"
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const source = fs.readFileSync(process.argv[1], 'utf8');

function probe(hostname, pathname) {
    const window = {};
    window.top = window;
    const context = vm.createContext({ window, location: { hostname, pathname, protocol: 'https:' } });
    vm.runInContext(source, context);
    return [
        vm.runInContext('globalThis.__LiminalPrimeMainV040 === true', context),
        vm.runInContext(`!("ads" in JSON.parse('{"ads":[1]}'))`, context),
    ];
}

for (const host of ['www.amazon.co.uk', 'www.amazon.de', 'www.amazon.co.jp']) {
    assert.deepEqual(probe(host, '/gp/video'), [true, true], host);
    assert.deepEqual(probe(host, '/gp/video/detail'), [true, true], host);
    assert.deepEqual(probe(host, '/gp/videoish'), [true, false], host);
}
for (const host of ['www.primevideo.com', 'primevideo.com']) {
    assert.deepEqual(probe(host, '/detail'), [true, true], host);
}
assert.deepEqual(probe('www.amazon.de.example', '/gp/video'), [false, false]);
"#,
            ])
            .arg(path.path())
            .output()
            .expect("Node is required for the generated scriptlet VM test");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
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

    #[test]
    fn chatgpt_perf_is_host_scoped_and_shares_the_pause_and_override_gates() {
        let site = BlockerSite::try_from("chatgpt.com".to_owned()).unwrap();
        let source = bundle(Some(""), [&site], &[]).unwrap();
        let pause = source.find(r#"new Set(["chatgpt.com"])"#).unwrap();
        let route = source.find("host === 'chatgpt.com'").unwrap();
        let adapter = source.find("__run('chatgpt-perf',").unwrap();
        assert!(pause < route && route < adapter);
        assert!(source.contains("zeus-chatgpt-perf-style"));

        let disabled = bundle(Some(""), [], &["chatgpt-perf".into()]).unwrap();
        assert!(!disabled.contains("__run('chatgpt-perf',"));
        assert!(!disabled.contains("zeus-chatgpt-perf-style"));
        #[cfg(feature = "zeus-qa-trace")]
        assert!(disabled.contains("__zt('chatgpt-perf','skipped','qa_override_disabled')"));
    }

    #[test]
    fn youtube_prewarm_is_bundled_under_youtube_and_can_be_disabled() {
        let source = bundle(Some(""), [], &[]).unwrap();
        let youtube = source.split_once("host === 'www.youtube.com'").unwrap().1;
        assert!(youtube.contains("__run('youtube-midroll',"));
        assert!(youtube.contains("__run('youtube-prewarm',"));
        assert!(youtube.contains("zeus_yt_prewarm_intent"));

        let disabled = bundle(Some(""), [], &["youtube-prewarm".into()]).unwrap();
        assert!(!disabled.contains("zeus_yt_prewarm_intent"));
        assert!(disabled.contains("__run('youtube-midroll',"));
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
    fn individual_filter_scriptlet_override_preserves_other_calls() {
        let filter = concat!(
            "(function () {\n(function () {\nconst entry = 0;\n",
            "const runs = [function () {\n",
            "try {\nzephiumPlayerMarker()\n} catch ( e ) { }\n",
            "try {\nzephiumJsonPruneFetchResponse(\"ads\")\n} catch ( e ) { }\n",
            "try {\nzephiumSetConstant(\"qaFlag\",\"true\")\n} catch ( e ) { }\n",
            "}];\nruns[entry]();\n})();\n})();\n",
        );

        for name in [
            "zephiumPlayerMarker",
            "zephium-player-marker",
            "zephium_player_marker",
        ] {
            let source = bundle(Some(filter), [], &[name.to_owned()]).unwrap();
            assert!(!source.contains("zephiumPlayerMarker("), "{name}");
            assert!(source.contains(
                "__qaRecord({ scriptlet: 'zephiumPlayerMarker', phase: 'skipped_by_override', status: 'skipped', reason: 'disabled_scriptlets_override' });"
            ), "{name}");
            assert!(source.contains(r#"__qaInvoke('zephiumJsonPruneFetchResponse', function __qaInvokeFilter() { return zephiumJsonPruneFetchResponse("ads"); }, null)"#));
            assert!(source.contains(r#"__qaInvoke('zephiumSetConstant', function __qaInvokeFilter() { return zephiumSetConstant("qaFlag","true"); }, "qaFlag")"#));
            assert!(source.contains("runs[entry]();"));
        }
    }

    #[cfg(feature = "zeus-qa-trace")]
    #[test]
    fn traced_filter_dispatch_emits_each_call_once_per_entry() {
        let call = "try {\nzephiumSetConstant(\"googletag\",\"undefined\")\n} catch ( e ) { }";
        let distinct = "try {\nzephiumSetConstant(\"googletag\",\"false\")\n} catch ( e ) { }";
        let filter = format!(
            "(function () {{\n(function () {{\nconst entry = 0;\n\
             const runs = [function () {{\n{call}\n{distinct}\n{call}\n}},\n\
             function () {{\n{call}\n}}];\nruns[entry]();\n}})();\n}})();\n"
        );

        let source = trace_filter_dispatch(&filter, &[]).unwrap();
        let (first, second) = source.split_once("},\nfunction __qaDispatch() {").unwrap();
        let original_call = r#"return zephiumSetConstant("googletag","undefined");"#;
        let distinct_call = r#"return zephiumSetConstant("googletag","false");"#;
        assert_eq!(first.matches(original_call).count(), 1);
        assert_eq!(first.matches(distinct_call).count(), 1);
        assert!(first.find(original_call).unwrap() < first.find(distinct_call).unwrap());
        assert_eq!(second.matches(original_call).count(), 1);

        let output = std::process::Command::new("node")
            .args([
                "-e",
                r#"
const assert = require('node:assert/strict');
const vm = require('node:vm');
const calls = [];
vm.runInNewContext(process.argv[1], {
    __qaFilterEntered: false,
    __zt() {},
    __qaInvoke(_name, invoke) { invoke(); },
    zephiumSetConstant(...args) { calls.push(args); },
});
assert.deepEqual(calls, [['googletag', 'undefined'], ['googletag', 'false']]);
"#,
                &source,
            ])
            .output()
            .expect("Node is required for the generated scriptlet VM test");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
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
        assert!(trace_filter_dispatch(filter, &[]).is_some());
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
