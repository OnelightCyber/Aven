//! Clean links in the pages themselves: a page that is about to load an
//! address carrying tracking parameters (a link clicked, a redirection on the
//! way) loads it without them instead. The shell sets the person's choice
//! before any view exists and again when it changes; every view reads it as
//! each load starts. What counts as tracking is `aven_core::clean_links`.

use std::sync::atomic::{AtomicBool, Ordering};

static WANTED: AtomicBool = AtomicBool::new(false);

pub(crate) fn set(on: bool) {
    WANTED.store(on, Ordering::Relaxed);
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn wanted() -> bool {
    WANTED.load(Ordering::Relaxed)
}

/// How long the same cleaned address is not cleaned again: a site that puts
/// its tag straight back gets it, rather than a load that never ends.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) const AGAIN_AFTER: std::time::Duration = std::time::Duration::from_secs(5);

/// What one view remembers to stop a site and the cleaning from taking
/// turns for ever: the last address it cleaned to, and when.
#[derive(Default)]
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) struct LastCleaned(Option<(String, std::time::Instant)>);

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
impl LastCleaned {
    /// Whether to clean towards `cleaned` now, noting it if so.
    pub(crate) fn admit(&mut self, cleaned: &str, now: std::time::Instant) -> bool {
        if self
            .0
            .as_ref()
            .is_some_and(|(last, at)| last == cleaned && now.duration_since(*at) < AGAIN_AFTER)
        {
            return false;
        }
        self.0 = Some((cleaned.to_owned(), now));
        true
    }
}

/// The address a load should go to instead, when it is a new page carrying
/// trackers and sends no form: `None` leaves the load as it is.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn replacement(uri: &str, new_document: bool, sends_body: bool) -> Option<String> {
    if !wanted() || !new_document || sends_body {
        return None;
    }
    aven_core::clean_links::clean_str(uri)
}

#[cfg(test)]
mod tests {
    use super::*;

    // The choice is process-wide; tests that set it take turns.
    static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn only_a_new_page_without_a_form_is_cleaned_and_only_when_wanted() {
        let _serial = SERIAL
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let tracked = "https://example.com/a?id=1&fbclid=x";
        set(false);
        assert_eq!(replacement(tracked, true, false), None, "turned off");
        set(true);
        assert_eq!(
            replacement(tracked, true, false),
            Some("https://example.com/a?id=1".to_owned())
        );
        assert_eq!(
            replacement(tracked, false, false),
            None,
            "a reload or a step back"
        );
        assert_eq!(
            replacement(tracked, true, true),
            None,
            "a form sending its fields"
        );
        assert_eq!(replacement("https://example.com/a?id=1", true, false), None);
        set(false);
    }

    #[test]
    fn a_site_that_puts_its_tag_back_is_let_through_for_a_while() {
        let start = std::time::Instant::now();
        let mut last = LastCleaned::default();
        assert!(last.admit("https://example.com/a", start));
        assert!(
            !last.admit(
                "https://example.com/a",
                start + std::time::Duration::from_secs(1)
            ),
            "the same address again at once"
        );
        assert!(last.admit(
            "https://example.com/b",
            start + std::time::Duration::from_secs(1)
        ));
        assert!(last.admit(
            "https://example.com/b",
            start + std::time::Duration::from_secs(1) + AGAIN_AFTER
        ));
    }
}
