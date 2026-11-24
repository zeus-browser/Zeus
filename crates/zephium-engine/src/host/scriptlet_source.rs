use zephium_core::blocker::scriptlet_program_with_pauses;
#[cfg(all(target_os = "windows", feature = "zeus-native-site-adblock"))]
use zephium_core::blocker::BlockerSite;
use zephium_core::ids::ProfileId;

use super::EngineHost;

impl EngineHost {
    /// The profile's applied cosmetic policy and its paused-site preferences
    /// govern document-start scripts, including bundled Windows site adapters.
    /// None without an applied cosmetic policy or site preferences.
    pub(super) fn scriptlet_source(&self, profile: ProfileId) -> Option<String> {
        let sites = self
            .blocker_sites
            .get(&profile)
            .and_then(|sites| sites.borrow().clone());
        let applied = self
            .content_policies
            .get(&profile)
            .and_then(|policy| policy.applied.as_ref());
        #[cfg(all(target_os = "windows", feature = "zeus-blocker-qa-trace"))]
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
        #[cfg(all(target_os = "windows", feature = "zeus-native-site-adblock"))]
        {
            let scriptlets = cosmetics.scriptlet_program();
            return bundled_scriptlet_source(
                Some(scriptlets.as_deref().unwrap_or("")),
                sites.paused_sites(),
            );
        }
        #[cfg(not(all(target_os = "windows", feature = "zeus-native-site-adblock")))]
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
#[cfg(all(target_os = "windows", feature = "zeus-native-site-adblock"))]
fn bundled_scriptlet_source<'a>(
    filter_scriptlets: Option<&str>,
    paused_sites: impl IntoIterator<Item = &'a BlockerSite>,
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
        const YOUTUBE_MIDROLL: &str = include_str!("native_site_adapters/youtube-midroll.js");
        // WebView2 installs this on every document, including frames. Run the
        // adapters only in top-level HTTPS documents on the exact reviewed
        // hosts; Amazon also requires its /gp/video route.
        format!(
            "{}
(()=>{{
  'use strict';
  if (window.top !== window || location.protocol !== 'https:') return;
  const host = location.hostname.toLowerCase().replace(/\\.$/, '');
  const path = location.pathname;
  if (host === 'www.primevideo.com' ||
      ((host === 'www.amazon.co.jp' || host === 'www.amazon.com') &&
       (path === '/gp/video' || path.startsWith('/gp/video/')))) {{
{}
  }} else if (host === 'zeta-ai.io') {{
{}
  }} else if (host === 'www.twitch.tv') {{
{}
  }} else if (host === 'abema.tv' || host.endsWith('.abema.tv')) {{
{}
  }} else if (host === 'tver.jp') {{
{}
  }} else if (host === 'www.youtube.com') {{
{}
  }}
}})();
",
            filter_scriptlets, PRIME, ZETA, TWITCH, ABEMA, TVER, YOUTUBE_MIDROLL
        )
    };
    Some(scriptlet_program_with_pauses(&program, paused_sites))
}

#[cfg(all(test, target_os = "windows", feature = "zeus-native-site-adblock"))]
mod tests {
    use super::*;

    #[test]
    fn native_adapters_are_in_the_existing_pause_wrapper() {
        let site = BlockerSite::try_from("www.primevideo.com".to_owned()).unwrap();
        let source = bundled_scriptlet_source(Some("filterScriptlet();"), [&site]).unwrap();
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
    fn source_without_filter_scriptlets_still_has_native_adapters() {
        assert!(bundled_scriptlet_source(None, []).is_none());
        let source = bundled_scriptlet_source(Some(""), []).unwrap();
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
