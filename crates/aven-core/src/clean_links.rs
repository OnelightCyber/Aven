//! Clean links: the parts of an address that only follow the person from site
//! to site (click identifiers, campaign tags, share identifiers) taken out
//! before a page opens or a link is copied. What the page itself shows never
//! depends on them, so nothing else in the address changes: the other
//! parameters keep their order and their exact spelling.

/// The setting that turns cleaning on and off.
pub const SETTING: &str = "privacy.clean-links";

/// Longest address cleaned; anything longer is left exactly as it is.
pub const MAX_URL_BYTES: usize = 8 * 1024;

/// Parameters that track wherever they appear, compared without case.
const EVERYWHERE: &[&str] = &[
    // Ad click identifiers.
    "fbclid",
    "gclid",
    "gclsrc",
    "dclid",
    "gbraid",
    "wbraid",
    "gad_source",
    "msclkid",
    "yclid",
    "ysclid",
    "twclid",
    "ttclid",
    "li_fat_id",
    "ndclid",
    "srsltid",
    "rb_clickid",
    "wickedid",
    "_openstat",
    // Mail campaigns.
    "mc_cid",
    "mc_eid",
    "_hsenc",
    "_hsmi",
    "__hssc",
    "__hstc",
    "__hsfp",
    "hsctatracking",
    "mkt_tok",
    "oly_anon_id",
    "oly_enc_id",
    "vero_id",
    "vero_conv",
    "__s",
    // Share identifiers.
    "igshid",
    "igsh",
    "mibextid",
];

/// Parameters by the start of their name, compared without case.
const PREFIXES: &[&str] = &["utm_"];

/// Parameters that track only on some sites, where they mean nothing else.
/// The host matches itself and its subdomains.
const ON_SITES: &[(&[&str], &[&str])] = &[
    (&["youtube.com", "youtu.be"], &["si"]),
    (&["spotify.com"], &["si"]),
    (
        &["tiktok.com"],
        &["is_from_webapp", "sender_device", "_r", "_t"],
    ),
    (&["reddit.com"], &["share_id", "rdt"]),
    (
        &["linkedin.com"],
        &[
            "trk",
            "trackingid",
            "lipi",
            "midtoken",
            "midsig",
            "trkemail",
        ],
    ),
];

/// Share tags of a post on X: only on a post's address, where `s` and `t`
/// say nothing about the post.
const POST_SITES: &[&str] = &["x.com", "twitter.com"];
const POST_TAGS: &[&str] = &["s", "t"];

fn on_site(host: &str, site: &str) -> bool {
    host == site
        || host
            .strip_suffix(site)
            .is_some_and(|rest| rest.ends_with('.'))
}

/// Whether the parameter `key` only tracks, on `host` at `path`.
pub fn is_tracking(host: &str, path: &str, key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    if EVERYWHERE.contains(&key.as_str()) || PREFIXES.iter().any(|prefix| key.starts_with(prefix)) {
        return true;
    }
    if ON_SITES.iter().any(|(sites, keys)| {
        keys.contains(&key.as_str()) && sites.iter().any(|site| on_site(&host, site))
    }) {
        return true;
    }
    POST_TAGS.contains(&key.as_str())
        && POST_SITES.iter().any(|site| on_site(&host, site))
        && path.contains("/status/")
}

/// A parameter's name as the query spells it, decoded for comparison.
fn key_of(pair: &str) -> String {
    let raw = pair.split_once('=').map_or(pair, |(key, _)| key);
    url::form_urlencoded::parse(raw.as_bytes())
        .next()
        .map(|(key, _)| key.into_owned())
        .unwrap_or_default()
}

/// `url` without its tracking parameters, or `None` when it has none or is
/// not a web address. Only the query changes; the rest stays byte for byte.
pub fn clean(url: &url::Url) -> Option<url::Url> {
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    let host = url.host_str()?;
    let query = url.query()?;
    let path = url.path();
    let mut dropped = false;
    let kept: Vec<&str> = query
        .split('&')
        .filter(|pair| {
            if pair.is_empty() {
                return true;
            }
            let tracking = is_tracking(host, path, &key_of(pair));
            dropped |= tracking;
            !tracking
        })
        .collect();
    if !dropped {
        return None;
    }
    let kept: Vec<&str> = kept.into_iter().filter(|pair| !pair.is_empty()).collect();
    let query = kept.join("&");
    let mut cleaned = url.clone();
    cleaned.set_query((!query.is_empty()).then_some(query.as_str()));
    Some(cleaned)
}

/// `clean` for an address as text; `None` for one too long, unreadable or
/// already clean.
pub fn clean_str(url: &str) -> Option<String> {
    if url.len() > MAX_URL_BYTES {
        return None;
    }
    let parsed = url::Url::parse(url).ok()?;
    clean(&parsed).map(String::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cleaned(url: &str) -> Option<String> {
        clean_str(url)
    }

    #[test]
    fn click_identifiers_and_campaign_tags_go_and_the_rest_stays_as_written() {
        assert_eq!(
            cleaned("https://shop.example/item?id=42&utm_source=news&utm_medium=mail&fbclid=IwAR0x&color=blue%20sky#reviews"),
            Some("https://shop.example/item?id=42&color=blue%20sky#reviews".to_owned())
        );
        assert_eq!(
            cleaned("https://example.com/a?gclid=abc"),
            Some("https://example.com/a".to_owned()),
            "nothing left, no question mark"
        );
        assert_eq!(
            cleaned("https://example.com/a?UTM_Source=x&q=1&MSCLKID=y&hsCtaTracking=z"),
            Some("https://example.com/a?q=1".to_owned()),
            "names compare without case"
        );
        // The kept parameters keep their spelling, plus signs included.
        assert_eq!(
            cleaned("https://example.com/search?q=a+b&utm_campaign=x&tag=%C3%A9t%C3%A9"),
            Some("https://example.com/search?q=a+b&tag=%C3%A9t%C3%A9".to_owned())
        );
    }

    #[test]
    fn an_address_without_trackers_is_left_alone() {
        for url in [
            "https://example.com/",
            "https://example.com/a?q=utm_source&source=feed",
            "https://example.com/a?id=1&&x=2",
            "https://example.com/#utm_source=fragment-is-the-page's",
            "http://localhost:8080/?si=1",
        ] {
            assert_eq!(cleaned(url), None, "{url}");
        }
    }

    #[test]
    fn site_tags_go_only_on_their_site() {
        assert_eq!(
            cleaned("https://www.youtube.com/watch?v=abc&si=SHARE"),
            Some("https://www.youtube.com/watch?v=abc".to_owned())
        );
        assert_eq!(
            cleaned("https://youtu.be/abc?si=SHARE&t=30"),
            Some("https://youtu.be/abc?t=30".to_owned()),
            "the start time stays"
        );
        assert_eq!(
            cleaned("https://open.spotify.com/track/1?si=abc"),
            Some("https://open.spotify.com/track/1".to_owned())
        );
        assert_eq!(
            cleaned("https://example.com/?si=1"),
            None,
            "si means something else elsewhere"
        );
        assert_eq!(
            cleaned("https://notyoutube.com/?si=1"),
            None,
            "a lookalike host is another site"
        );
        assert_eq!(
            cleaned("https://x.com/someone/status/1?s=20&t=abc"),
            Some("https://x.com/someone/status/1".to_owned())
        );
        assert_eq!(
            cleaned("https://x.com/search?q=rust&s=1"),
            None,
            "only a post's share tags"
        );
        assert_eq!(
            cleaned("https://www.linkedin.com/in/someone?trk=feed&lipi=x"),
            Some("https://www.linkedin.com/in/someone".to_owned())
        );
    }

    #[test]
    fn only_web_addresses_short_enough_are_read() {
        assert_eq!(cleaned("ftp://example.com/?utm_source=x"), None);
        assert_eq!(cleaned("about:blank"), None);
        assert_eq!(cleaned("not an address"), None);
        let long = format!(
            "https://example.com/?utm_source=x&q={}",
            "a".repeat(MAX_URL_BYTES)
        );
        assert_eq!(cleaned(&long), None);
    }

    #[test]
    fn an_encoded_name_is_read_as_its_name() {
        assert_eq!(
            cleaned("https://example.com/?%75tm_source=x&q=1"),
            Some("https://example.com/?q=1".to_owned())
        );
    }

    #[test]
    fn a_cleaned_address_is_already_clean() {
        let once = cleaned("https://www.youtube.com/watch?v=abc&si=x&utm_source=y&fbclid=z")
            .expect("cleaned");
        assert_eq!(cleaned(&once), None);
    }
}
