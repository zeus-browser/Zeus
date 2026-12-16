use crate::{BookmarkEntry, HistoryEntry, OmniboxSuggestion, TabInfo};
use url::{Host, Url};

fn destination(input: &str) -> Option<Url> {
    if input.is_empty() || input.contains(['\\', '\r', '\n', '\t']) {
        return None;
    }
    // An explicit scheme is intentional, including for intranet servers.
    if let Some((scheme, _)) = input.split_once("://")
        && (scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https"))
    {
        let mut url = Url::parse(input).ok()?;
        url.set_password(None).ok()?;
        url.set_username("").ok()?;
        return Some(url);
    }
    if input.contains(char::is_whitespace) || input.starts_with('/') {
        return None;
    }
    let authority = input.split(['/', '?', '#']).next()?;
    if authority.contains('@') {
        return None;
    }
    let mut url = Url::parse(&format!("https://{input}")).ok()?;
    match url.host()? {
        Host::Domain("localhost") | Host::Ipv6(_) => url.set_scheme("http").ok()?,
        Host::Ipv4(ip) => {
            // WHATWG URLs also parse single numbers like "2026" as IPv4.
            if authority
                .split(':')
                .next()?
                .parse::<std::net::Ipv4Addr>()
                .ok()?
                != ip
            {
                return None;
            }
            url.set_scheme("http").ok()?;
        }
        Host::Domain(host) => {
            let host = host.strip_suffix('.').unwrap_or(host);
            let (_, tld) = host.rsplit_once('.')?;
            if !psl::suffix(tld.as_bytes()).is_some_and(|s| s.is_known())
                || host.len() > 253
                || host.split('.').any(|label| {
                    label.is_empty()
                        || label.len() > 63
                        || label.starts_with('-')
                        || label.ends_with('-')
                        || !label
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
                })
            {
                return None;
            }
        }
    }
    Some(url)
}

pub fn search_url(engine: &str, query: &str) -> Url {
    let base = match engine {
        "duckduckgo" => "https://duckduckgo.com/",
        "bing" => "https://www.bing.com/search",
        "kagi" => "https://kagi.com/search",
        "perplexity" => "https://www.perplexity.ai/search",
        _ => "https://www.google.com/search",
    };
    let mut url = Url::parse(base).expect("fixed search URL");
    url.query_pairs_mut().append_pair("q", query);
    url
}

pub fn classify_with_engine(input: &str, engine: &str) -> OmniboxSuggestion {
    let query = input.trim();
    let (kind, url) = match destination(query) {
        Some(url) => ("url", url),
        None => ("search", search_url(engine, query)),
    };
    OmniboxSuggestion {
        kind: kind.into(),
        title: if kind == "url" {
            url.to_string()
        } else {
            query.into()
        },
        url: url.into(),
        tab_id: None,
    }
}

pub fn classify(input: &str) -> OmniboxSuggestion {
    classify_with_engine(input, "google")
}

pub fn suggest_with_engine(
    query: &str,
    engine: &str,
    tabs: &[TabInfo],
    history: &[HistoryEntry],
    bookmarks: &[BookmarkEntry],
) -> Vec<OmniboxSuggestion> {
    let query = query.trim();
    if query.is_empty() {
        return Vec::new();
    }
    let needle = query.to_lowercase();
    let mut results = vec![classify_with_engine(query, engine)];
    let candidates = tabs
        .iter()
        .filter_map(|tab| Some(("tab", &tab.title, tab.url.as_ref()?, Some(&tab.id))))
        .chain(
            bookmarks
                .iter()
                .map(|b| ("bookmark", &b.title, &b.url, None)),
        )
        .chain(history.iter().map(|h| ("history", &h.title, &h.url, None)));
    for (kind, title, url, tab_id) in candidates {
        if title.to_lowercase().contains(&needle) || url.to_lowercase().contains(&needle) {
            results.push(OmniboxSuggestion {
                kind: kind.into(),
                title: title.clone(),
                url: url.clone(),
                tab_id: tab_id.cloned(),
            });
            if results.len() == 10 {
                break;
            }
        }
    }
    results
}

pub fn suggest(
    query: &str,
    tabs: &[TabInfo],
    history: &[HistoryEntry],
    bookmarks: &[BookmarkEntry],
) -> Vec<OmniboxSuggestion> {
    suggest_with_engine(query, "google", tabs, history, bookmarks)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dotted_words_and_numbers_are_not_implicitly_sites() {
        for input in [
            "rust",
            "2026",
            "x.unknownword",
            "not..com",
            "a@example.com",
            "javascript:alert(1)",
            "file:///C:/",
            "a b.org",
            "日本語 + &?#",
        ] {
            let item = classify(input);
            assert_eq!(item.kind, "search", "{input}");
            let search = Url::parse(&item.url).unwrap();
            assert_eq!(search.host_str(), Some("www.google.com"));
            assert_eq!(search.query_pairs().next().unwrap().1, input);
        }
    }

    #[test]
    fn recognizes_http_hosts_international_domains_and_local_ports() {
        for input in [
            "example.co.uk",
            "例え.jp",
            "www.example.dev/a?q=1",
            "http://intranet",
            "localhost:3000",
            "127.0.0.1:8888",
            "[::1]:9000",
        ] {
            assert_eq!(classify(input).kind, "url", "{input}");
        }
        assert_eq!(classify("EXAMPLE.COM").url, "https://example.com/");
        assert_eq!(
            classify("https://user:pass@example.com").url,
            "https://example.com/"
        );
    }

    #[test]
    fn direct_action_precedes_matching_tab() {
        let tab = TabInfo {
            id: "7".into(),
            title: "Example".into(),
            url: Some("https://example.com/".into()),
            loading: false,
            can_go_back: false,
            can_go_forward: false,
            favicon_url: None,
            audible: false,
            muted: false,
            kind: "web".into(),
        };
        for (query, kind) in [("example", "search"), ("example.com", "url")] {
            let items = suggest(query, std::slice::from_ref(&tab), &[], &[]);
            assert_eq!(items[0].kind, kind);
            assert_eq!(items[1].tab_id.as_deref(), Some("7"));
        }
    }
}
