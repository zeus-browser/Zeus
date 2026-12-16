use adblock::{request::Request, Engine};
use flate2::read::GzDecoder;
use std::collections::HashSet;
use std::io::Read;
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Arc, RwLock,
};
use url::Url;

const SEED_GZ: [&[u8]; 9] = [
    include_bytes!("../assets/seed/easylist.txt.gz"),
    include_bytes!("../assets/seed/easyprivacy.txt.gz"),
    include_bytes!("../assets/seed/ublock-filters.txt.gz"),
    include_bytes!("../assets/seed/ublock-privacy.txt.gz"),
    include_bytes!("../assets/seed/ublock-quick-fixes.txt.gz"),
    include_bytes!("../assets/seed/ublock-unbreak.txt.gz"),
    include_bytes!("../assets/seed/ublock-badware.txt.gz"),
    include_bytes!("../assets/seed/ublock-link-shorteners.txt.gz"),
    include_bytes!("../assets/seed/ublock-resource-abuse.txt.gz"),
];

const BASELINE: &str = "||doubleclick.net^
||googlesyndication.com^
||googleadservices.com^
||pagead2.googlesyndication.com^
||adservice.google.com^
||amazon-adsystem.com^
||ads.youtube.com^
||s.youtube.com/api/stats/ads^
||youtube.com/pagead/
||youtube.com/ptracking^
||youtube.com/api/stats/qoe?adformat";

const YOUTUBE_SELECTORS: &str = "ytd-ad-slot-renderer, ytd-in-feed-ad-layout-renderer, \
    #player-ads, .ytp-ad-module, .ytp-ad-overlay-container";

pub struct BlockerEngine {
    engine: RwLock<Engine>,
    full_seed_loaded: AtomicBool,
    enabled: AtomicBool,
    network_enabled: AtomicBool,
    scriptlets_enabled: AtomicBool,
    blocked_count: AtomicU64,
    disabled_hosts: RwLock<HashSet<String>>,
}

impl Default for BlockerEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl BlockerEngine {
    pub fn new() -> Self {
        let rules = format!("{BASELINE}\n{}", include_str!("../assets/zeus_rules.txt"));
        Self {
            engine: RwLock::new(Engine::new_with_list_text(rules)),
            full_seed_loaded: AtomicBool::new(false),
            enabled: AtomicBool::new(true),
            network_enabled: AtomicBool::new(true),
            scriptlets_enabled: AtomicBool::new(true),
            blocked_count: AtomicU64::new(0),
            disabled_hosts: RwLock::default(),
        }
    }

    /// Decompresses and compiles the full V1 EasyList/EasyPrivacy/uBlock seed
    /// in a background thread so startup never blocks the UI window.
    pub fn load_full_seed_async(this: Arc<Self>) {
        std::thread::Builder::new()
            .name("zeus-blocker-seed".into())
            .spawn(move || {
                let mut combined =
                    String::with_capacity(6 * 1024 * 1024);
                combined.push_str(BASELINE);
                combined.push('\n');
                combined.push_str(include_str!("../assets/zeus_rules.txt"));
                combined.push('\n');
                for gz in SEED_GZ {
                    let mut dec = GzDecoder::new(gz);
                    let _ = dec.read_to_string(&mut combined);
                    combined.push('\n');
                }
                let next = Engine::new_with_list_text(combined);
                if let Ok(mut guard) = this.engine.write() {
                    *guard = next;
                    this.full_seed_loaded.store(true, Ordering::Relaxed);
                }
            })
            .ok();
    }

    pub fn full_seed_loaded(&self) -> bool {
        self.full_seed_loaded.load(Ordering::Relaxed)
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Relaxed);
        if enabled {
            self.network_enabled.store(true, Ordering::Relaxed);
            self.scriptlets_enabled.store(true, Ordering::Relaxed);
        }
    }

    pub fn ablation_mode(&self) -> &'static str {
        if !self.is_enabled() {
            return "raw_mode";
        }
        match (
            self.network_enabled.load(Ordering::Relaxed),
            self.scriptlets_enabled.load(Ordering::Relaxed),
        ) {
            (true, true) => "baseline_default",
            (false, true) => "no_network_block",
            (true, false) => "no_scriptlets",
            (false, false) => "raw_mode",
        }
    }

    pub fn set_ablation_mode(&self, mode: &str) -> Result<&'static str, String> {
        let (en, net, scr, label) = match mode {
            "baseline_default" => (true, true, true, "baseline_default"),
            "no_network_block" => (true, false, true, "no_network_block"),
            "no_scriptlets" => (true, true, false, "no_scriptlets"),
            "raw_mode" => (false, false, false, "raw_mode"),
            _ => {
                return Err(
                    "invalid ablation mode (expected baseline_default, no_network_block, no_scriptlets, or raw_mode)"
                        .into(),
                )
            }
        };
        self.enabled.store(en, Ordering::Relaxed);
        self.network_enabled.store(net, Ordering::Relaxed);
        self.scriptlets_enabled.store(scr, Ordering::Relaxed);
        Ok(label)
    }

    fn host_key(host: &str) -> String {
        host.trim().trim_end_matches('.').to_ascii_lowercase()
    }

    pub fn set_host_disabled(&self, host: &str, disabled: bool) {
        let host = Self::host_key(host);
        let mut hosts = self.disabled_hosts.write().unwrap_or_else(|e| e.into_inner());
        if disabled {
            hosts.insert(host);
        } else {
            hosts.remove(&host);
        }
    }

    pub fn is_host_disabled(&self, host: &str) -> bool {
        self.disabled_hosts
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .contains(&Self::host_key(host))
    }

    pub fn blocked_count(&self) -> u64 {
        self.blocked_count.load(Ordering::Relaxed)
    }

    pub fn should_block(&self, url: &str, source_url: &str, resource_type: &str) -> bool {
        if !self.is_enabled()
            || !self.network_enabled.load(Ordering::Relaxed)
            || !Url::parse(url).is_ok_and(|u| matches!(u.scheme(), "http" | "https"))
            || Url::parse(source_url)
                .is_ok_and(|u| u.host_str().is_some_and(|h| self.is_host_disabled(h)))
        {
            return false;
        }
        // No HTTP method is supplied by this interface.
        let Ok(req) = Request::new(url, source_url, resource_type, "") else {
            return false;
        };
        let matched = self
            .engine
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .check_network_request(&req)
            .should_block();
        if matched {
            self.blocked_count.fetch_add(1, Ordering::Relaxed);
        }
        matched
    }

    pub fn document_start_script(&self, page_url: &str) -> Option<String> {
        let page = Url::parse(page_url).ok()?;
        let host = page.host_str()?;
        if !self.is_enabled()
            || !self.scriptlets_enabled.load(Ordering::Relaxed)
            || self.is_host_disabled(host)
        {
            return None;
        }
        let youtube = matches!(host, "www.youtube.com" | "m.youtube.com" | "music.youtube.com");
        let resources = self
            .engine
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .url_cosmetic_resources(page_url);
        let mut selectors: Vec<_> = resources.hide_selectors.into_iter().collect();
        selectors.sort_unstable();
        if youtube {
            selectors.push(YOUTUBE_SELECTORS.to_owned());
        }
        if selectors.is_empty() {
            return None;
        }
        let mut script = String::from("(() => {\n");
        if youtube {
            script.push_str(include_str!("../assets/youtube_eafg.js"));
            script.push_str(
                r#"
zephiumYoutubeEafg();
(() => {
  const restoreUnmuted = () => {
    try {
      const player = document.getElementById('movie_player');
      if (!player || typeof player.isMuted !== 'function' || !player.isMuted()) return;
      let userWantedMuted = false;
      try {
        const raw = localStorage.getItem('yt-player-volume');
        if (raw) {
          const outer = JSON.parse(raw);
          const inner = typeof outer?.data === 'string' ? JSON.parse(outer.data) : outer?.data;
          if (inner && inner.muted === true) userWantedMuted = true;
        }
      } catch {}
      if (!userWantedMuted && typeof player.unMute === 'function') {
        player.unMute();
      }
    } catch {}
  };
  document.addEventListener('yt-navigate-finish', () => setTimeout(restoreUnmuted, 150));
  document.addEventListener('DOMContentLoaded', () => setTimeout(restoreUnmuted, 300), { once: true });
  window.addEventListener('load', () => setTimeout(restoreUnmuted, 400), { once: true });
})();
"#,
            );
        }
        // Escape the CSS as a JS string, never as HTML.
        let css = selectors.join(",\n") + " { display: none !important; }";
        script.push_str("const css = '");
        for ch in css.chars() {
            script.extend(ch.escape_default());
        }
        script.push_str(r#"';
const install = () => {
    if (document.querySelector('style[data-zeus-cosmetic]')) return;
    const style = document.createElement('style');
    style.setAttribute('data-zeus-cosmetic', '');
    style.textContent = css;
    (document.head || document.documentElement).appendChild(style);
};
if (document.documentElement) install();
else document.addEventListener('DOMContentLoaded', install, { once: true });
})();"#);
        Some(script)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "https://www.youtube.com/watch?v=test";
    const AD: &str = "https://doubleclick.net/ad.js";

    #[test]
    fn blocks_and_counts_ads() {
        fn assert_thread_safe<T: Send + Sync>() {}
        assert_thread_safe::<BlockerEngine>();
        let engine = BlockerEngine::new();
        assert!(engine.should_block(AD, PAGE, "script"));
        assert!(engine.should_block("https://www.youtube.com/pagead/adview", PAGE, "image"));
        assert_eq!(engine.blocked_count(), 2);
    }

    #[test]
    fn allows_content() {
        let engine = BlockerEngine::new();
        for url in ["https://www.youtube.com/watch?v=dQw4w9WgXcQ", "https://github.com/"] {
            assert!(!engine.should_block(url, PAGE, "document"));
        }
        assert!(!engine.should_block("ftp://doubleclick.net/ad.js", PAGE, "script"));
        assert_eq!(engine.blocked_count(), 0);
    }

    #[test]
    fn respects_switches() {
        let engine = BlockerEngine::new();
        engine.set_enabled(false);
        assert!(!engine.should_block(AD, PAGE, "script"));
        assert!(engine.document_start_script(PAGE).is_none());
        engine.set_enabled(true);
        engine.set_host_disabled("WWW.YouTube.com", true);
        assert!(!engine.should_block(AD, PAGE, "script"));
        assert!(engine.document_start_script(PAGE).is_none());
        assert_eq!(engine.blocked_count(), 0);
        assert!(engine.should_block(AD, "https://github.com/", "script"));
        engine.set_host_disabled("www.youtube.com", false);
        assert!(engine.should_block(AD, PAGE, "script"));
    }

    #[test]
    fn injects_youtube_script() {
        let engine = BlockerEngine::new();
        let script = engine.document_start_script(PAGE).unwrap();
        assert!(script.contains("eAFgAQ"));
        assert!(script.contains("zephiumYoutubeEafg();"));
        assert!(script.contains("data-zeus-cosmetic"));
        assert!(script.contains("#player-ads"));
    }

    #[test]
    fn ablation_modes_isolate_network_and_scriptlet_layers() {
        let engine = BlockerEngine::new();
        assert_eq!(engine.ablation_mode(), "baseline_default");
        assert!(engine.should_block(AD, PAGE, "script"));
        assert!(engine.document_start_script(PAGE).is_some());

        assert_eq!(
            engine.set_ablation_mode("no_network_block").unwrap(),
            "no_network_block"
        );
        assert!(!engine.should_block(AD, PAGE, "script"));
        assert!(engine.document_start_script(PAGE).is_some());

        assert_eq!(
            engine.set_ablation_mode("no_scriptlets").unwrap(),
            "no_scriptlets"
        );
        assert!(engine.should_block(AD, PAGE, "script"));
        assert!(engine.document_start_script(PAGE).is_none());

        assert_eq!(engine.set_ablation_mode("raw_mode").unwrap(), "raw_mode");
        assert!(!engine.should_block(AD, PAGE, "script"));
        assert!(engine.document_start_script(PAGE).is_none());

        assert!(engine.set_ablation_mode("invalid_mode").is_err());
        assert_eq!(
            engine.set_ablation_mode("baseline_default").unwrap(),
            "baseline_default"
        );
    }
}
