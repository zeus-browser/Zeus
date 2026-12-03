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
        #[cfg(all(target_os = "windows", feature = "zeus-qa-trace"))]
        let (disable_all, disabled_names) =
            crate::platform::windows::scriptlet_override_for(profile);
        #[cfg(all(target_os = "windows", feature = "zeus-qa-trace"))]
        if disable_all {
            return Some("window.__zeusQaScriptletTrace?.record({scriptlet:'all',phase:'skipped',target:'document_start_scriptlets',op:'register',before_preview:'policy_selected',after_preview:'disabled',reason:'qa_override_raw_or_disabled'});".into());
        }
        let sites = self
            .blocker_sites
            .get(&profile)
            .and_then(|sites| sites.borrow().clone());
        let applied = self
            .content_policies
            .get(&profile)
            .and_then(|policy| policy.applied.as_ref());
        #[cfg(all(target_os = "windows", feature = "zeus-qa-trace"))]
        {
            let generation = applied.map_or(0, |policy| policy.generation.get());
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
        let cosmetics = applied?.cosmetics.as_ref()?;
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

/// Built-in adapters share the existing scriptlet owner and the same
/// top-document paused-site gate. A profile with no cosmetic policy never
/// calls this function. None means disabled; Some("") permits the adapters
/// when a cosmetic policy contains no upstream filter scriptlet calls.
#[cfg(all(target_os = "windows", feature = "zeus"))]
fn bundled_scriptlet_source<'a>(
    filter_scriptlets: Option<&str>,
    paused_sites: impl IntoIterator<Item = &'a BlockerSite>,
    disabled_names: &[String],
) -> Option<String> {
    let filter_scriptlets = filter_scriptlets?;
    let program = {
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
        let trace_fn = r#"const __zt = (scriptlet, phase, reason) => {
    try {
        window.__zeusQaScriptletTrace?.record({
            scriptlet, phase, reason, target: scriptlet, op: 'register',
            status: phase === 'error' ? 'failed' : phase === 'skipped' ? 'skipped' : phase === 'applied' ? 'applied' : null,
            before_preview: phase === 'applied' || phase === 'error' ? 'running' : 'not_run',
            after_preview: phase === 'applied' ? 'returned' : phase === 'error' ? 'threw' : phase
        });
    } catch {}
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
        window.__zeusQaScriptletTrace?.record({
            scriptlet, phase: 'mutation', target, op, before_preview, after_preview, ...details
        });
    } catch {}
};
"#;
        #[cfg(not(feature = "zeus-qa-trace"))]
        let trace_fn = "const __zt = () => {}; const __ztMutation = null;\n";
        let skipped = |name| format!("__zt('{name}','skipped','qa_override_disabled');");
        let disabled = |name: &str| disabled_names.iter().any(|entry| entry == name);
        let adapter = |name, source| {
            if disabled(name) {
                skipped(name)
            } else {
                format!("__run('{name}', () => {{\n{source}\n}});")
            }
        };
        let filter = if disabled("filter_scriptlets") {
            skipped("filter_scriptlets")
        } else {
            format!(
                "__zt('filter_scriptlets','started');
try {{
{filter_scriptlets}
__zt('filter_scriptlets','applied');
}} catch {{ __zt('filter_scriptlets','error', 'execution_failed'); }}"
            )
        };
        format!(
            "{trace_fn}{filter}
(()=>{{
  'use strict';
  if (window.top !== window || location.protocol !== 'https:') return;
  const host = location.hostname.toLowerCase().replace(/\\.$/, '');
  const path = location.pathname;
  const __run = (name, fn) => {{ __zt(name,'started'); try {{ fn(); __zt(name,'applied'); }} catch {{ __zt(name,'error', 'execution_failed'); }} }};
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
        )
    };
    Some(scriptlet_program_with_pauses(&program, paused_sites))
}

#[cfg(all(test, target_os = "windows", feature = "zeus"))]
mod tests {
    use super::*;

    #[test]
    fn native_adapters_are_in_the_existing_pause_wrapper() {
        let site = BlockerSite::try_from("www.primevideo.com".to_owned()).unwrap();
        let source = bundled_scriptlet_source(Some("filterScriptlet();"), [&site], &[]).unwrap();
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
        let source = bundled_scriptlet_source(Some(""), [&site], &[]).unwrap();
        let pause = source.find(r#"new Set(["open.spotify.com"])"#).unwrap();
        let route = source.find("host === 'open.spotify.com'").unwrap();
        let adapter = source.find("__run('spotify',").unwrap();
        assert!(pause < route && route < adapter);
    }

    #[cfg(feature = "zeus-qa-trace")]
    #[test]
    fn spotify_adapter_is_omitted_by_the_named_qa_override() {
        let source = bundled_scriptlet_source(Some(""), [], &["spotify".into()]).unwrap();
        assert!(source.contains("host === 'open.spotify.com'"));
        assert!(!source.contains("__run('spotify',"));
        assert!(!source.contains("now-playing-widget"));
        assert!(source.contains("__zt('spotify','skipped','qa_override_disabled')"));
        assert!(source.contains("__run('prime',"));
    }

    #[cfg(feature = "zeus-qa-trace")]
    #[test]
    fn disabled_blocks_are_omitted_and_traced() {
        let source = bundled_scriptlet_source(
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
        let source = bundled_scriptlet_source(Some(""), [], &[]).unwrap();
        assert!(source.contains("phase: 'mutation', target, op, before_preview, after_preview"));
        assert!(
            source.contains(r#"traceMutation?.("prime","ads","prune","own property","absent")"#)
        );
        assert!(source.contains(r#"traceMutation?.("prime","MPD.Period","prune","#));
    }

    #[test]
    fn source_without_filter_scriptlets_still_has_native_adapters() {
        assert!(bundled_scriptlet_source(None, [], &[]).is_none());
        let source = bundled_scriptlet_source(Some(""), [], &[]).unwrap();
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
