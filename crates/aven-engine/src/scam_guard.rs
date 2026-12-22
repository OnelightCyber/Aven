//! Whether pages are watched for holding the person, and the sites that are
//! not. The shell sets both before any view exists and again when they
//! change; a view takes whatever is current as it is made.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::RwLock;

use aven_core::site_list::SiteList;
use url::Url;

static WANTED: AtomicBool = AtomicBool::new(false);
static TRUSTED: RwLock<Option<SiteList>> = RwLock::new(None);

/// Returns whether the choice changed.
pub(crate) fn set(on: bool) -> bool {
    WANTED.swap(on, Ordering::Relaxed) != on
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn wanted() -> bool {
    WANTED.load(Ordering::Relaxed)
}

/// Returns whether the list changed.
pub(crate) fn set_trusted(hosts: &[String]) -> bool {
    let sites = SiteList::parse(&hosts.join("\n"));
    let mut trusted = TRUSTED
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if trusted.as_ref().is_some_and(|trusted| *trusted == sites) {
        return false;
    }
    *trusted = Some(sites);
    true
}

/// Whether the person trusts the site `page` is on.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn trusted(page: &Url) -> bool {
    TRUSTED
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .as_ref()
        .is_some_and(|trusted| trusted.covers(page))
}

#[cfg(test)]
mod tests {
    use super::*;

    // One test: what it checks is one state for the whole process.
    #[test]
    fn the_choice_and_the_trusted_sites_are_what_was_last_said() {
        assert!(!wanted());
        assert!(set(true));
        assert!(!set(true));
        assert!(wanted());
        assert!(set(false));

        let page = |url: &str| Url::parse(url).expect("a page");
        assert!(!trusted(&page("https://work.example/")));
        assert!(set_trusted(&["work.example".to_owned()]));
        assert!(!set_trusted(&["work.example".to_owned()]));
        assert!(trusted(&page("https://app.work.example/day")));
        for other in [
            "https://work.example.evil.example/",
            "https://notwork.example/",
            "about:blank",
            "data:text/html,work.example",
        ] {
            assert!(!trusted(&page(other)), "{other}");
        }
        assert!(set_trusted(&[]));
        assert!(!trusted(&page("https://work.example/")));
    }
}
