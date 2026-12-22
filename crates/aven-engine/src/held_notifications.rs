//! Notifications web pages raise while Aven holds them back: a game is in
//! front, or the person is on air. The desktop says when to hold and takes
//! what was kept once nothing holds any more; until then the words stay in
//! memory here, bounded, and nothing is shown.
//!
//! A page cannot tell that it was held: its `show` event never comes, as when
//! the system itself is set not to disturb.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError, Weak};

/// What is kept in all, and from one site, so that a chatty page cannot push
/// the others out. Older ones go first and are only counted.
const MAX_HELD: usize = 32;
const MAX_PER_SITE: usize = 8;
const MAX_TITLE_CHARS: usize = 120;
const MAX_BODY_CHARS: usize = 240;

/// One notification a page raised, as plain text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageNotification {
    /// The host that raised it, from the browser and never from the page.
    pub site: String,
    pub title: String,
    pub body: String,
}

/// What was held, oldest first, and how many more were only counted.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HeldNotifications {
    pub notifications: Vec<PageNotification>,
    pub more: usize,
}

struct Held {
    notification: PageNotification,
    tag: String,
    /// The view of a private tab: closed before the end, its words go too.
    private: Option<Weak<AtomicBool>>,
}

struct Shelf {
    holding: bool,
    held: VecDeque<Held>,
    more: usize,
}

static SHELF: Mutex<Shelf> = Mutex::new(Shelf::new());

impl Shelf {
    const fn new() -> Self {
        Self {
            holding: false,
            held: VecDeque::new(),
            more: 0,
        }
    }

    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    fn raise(
        &mut self,
        origin: &str,
        tag: String,
        title: &str,
        body: &str,
        private: Option<Weak<AtomicBool>>,
    ) -> bool {
        if !self.holding {
            return false;
        }
        // Said by the browser, so it always parses; if not, it is still kept
        // off the screen, and counted without a name.
        let Some(site) = url::Url::parse(origin)
            .ok()
            .and_then(|origin| origin.host_str().map(str::to_owned))
        else {
            self.more += 1;
            return true;
        };
        // A page replaces its own notification by raising the same tag.
        if !tag.is_empty() {
            self.held
                .retain(|held| held.notification.site != site || held.tag != tag);
        }
        let of_site = |held: &Held| held.notification.site == site;
        if self.held.iter().filter(|held| of_site(held)).count() >= MAX_PER_SITE {
            if let Some(oldest) = self.held.iter().position(of_site) {
                self.held.remove(oldest);
                self.more += 1;
            }
        }
        if self.held.len() >= MAX_HELD {
            self.held.pop_front();
            self.more += 1;
        }
        self.held.push_back(Held {
            notification: PageNotification {
                title: words(title, MAX_TITLE_CHARS),
                body: words(body, MAX_BODY_CHARS),
                site,
            },
            tag,
            private,
        });
        true
    }

    fn take(&mut self) -> HeldNotifications {
        HeldNotifications {
            notifications: std::mem::take(&mut self.held)
                .into_iter()
                .filter(|held| {
                    held.private.as_ref().is_none_or(|view| {
                        view.upgrade()
                            .is_some_and(|open| open.load(Ordering::Acquire))
                    })
                })
                .map(|held| held.notification)
                .collect(),
            more: std::mem::take(&mut self.more),
        }
    }
}

/// Page text as one plain line, without the characters that could turn it
/// around, cut to a bounded length.
fn words(text: &str, most: usize) -> String {
    if text.trim().is_empty() {
        return String::new();
    }
    let spaced: String = text
        .chars()
        .take(most * 2)
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .collect();
    aven_core::item::sanitize_page_title(spaced.trim())
        .chars()
        .take(most)
        .collect()
}

fn shelf() -> std::sync::MutexGuard<'static, Shelf> {
    SHELF.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Says whether pages' notifications wait from now on.
pub fn hold(on: bool) {
    shelf().holding = on;
}

/// Hands over what was held, once.
pub fn take() -> HeldNotifications {
    shelf().take()
}

/// A page raised a notification. True when it is held, so the browser's own
/// must not be shown.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn raise(
    origin: &str,
    tag: String,
    title: &str,
    body: &str,
    private: Option<Weak<AtomicBool>>,
) -> bool {
    shelf().raise(origin, tag, title, body, private)
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn holding() -> bool {
    shelf().holding
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn holding() -> Shelf {
        Shelf {
            holding: true,
            ..Shelf::new()
        }
    }

    fn raise(shelf: &mut Shelf, origin: &str, tag: &str, title: &str) -> bool {
        shelf.raise(origin, tag.to_owned(), title, "", None)
    }

    #[test]
    fn nothing_is_kept_unless_aven_holds() {
        let mut shelf = Shelf::new();
        assert!(!raise(&mut shelf, "https://chat.example", "", "Hello"));
        assert_eq!(shelf.take(), HeldNotifications::default());
    }

    #[test]
    fn what_was_held_comes_out_once_in_order_and_under_its_real_site() {
        let mut shelf = holding();
        assert!(raise(&mut shelf, "https://chat.example", "", "One"));
        assert!(raise(&mut shelf, "https://mail.example:8443/", "", "Two"));
        let taken = shelf.take();
        let said: Vec<_> = taken
            .notifications
            .iter()
            .map(|held| (held.site.as_str(), held.title.as_str()))
            .collect();
        assert_eq!(said, [("chat.example", "One"), ("mail.example", "Two")]);
        assert_eq!(shelf.take(), HeldNotifications::default());
    }

    #[test]
    fn a_page_replaces_its_own_by_tag_and_never_another_sites() {
        let mut shelf = holding();
        raise(&mut shelf, "https://chat.example", "room", "1 message");
        raise(&mut shelf, "https://mail.example", "room", "New mail");
        raise(&mut shelf, "https://chat.example", "room", "2 messages");
        raise(&mut shelf, "https://chat.example", "", "Untagged");
        raise(&mut shelf, "https://chat.example", "", "Untagged");
        let titles: Vec<_> = shelf
            .take()
            .notifications
            .into_iter()
            .map(|held| held.title)
            .collect();
        assert_eq!(titles, ["New mail", "2 messages", "Untagged", "Untagged"]);
    }

    #[test]
    fn a_chatty_page_loses_its_own_oldest_and_everything_stays_bounded() {
        let mut shelf = holding();
        raise(&mut shelf, "https://mail.example", "", "Kept");
        for n in 0..500 {
            raise(&mut shelf, "https://spam.example", "", &format!("{n}"));
        }
        for n in 0..100 {
            raise(&mut shelf, &format!("https://s{n}.example"), "", "Hi");
        }
        assert_eq!(shelf.held.len(), MAX_HELD);
        let taken = shelf.take();
        assert_eq!(taken.notifications.len() + taken.more, 601);

        let mut shelf = holding();
        raise(&mut shelf, "https://mail.example", "", "Kept");
        for n in 0..500 {
            raise(&mut shelf, "https://spam.example", "", &format!("{n}"));
        }
        let taken = shelf.take();
        assert_eq!(taken.notifications[0].title, "Kept");
        assert_eq!(taken.notifications.len(), MAX_PER_SITE + 1);
        assert_eq!(taken.more, 500 - MAX_PER_SITE);
    }

    #[test]
    fn page_text_is_one_bounded_plain_line() {
        let mut shelf = holding();
        let long = "x".repeat(5_000);
        shelf.raise(
            "https://chat.example",
            String::new(),
            "Pay\u{202e}moc.live\u{0}\nnow",
            &long,
            None,
        );
        let held = shelf.take().notifications.remove(0);
        assert_eq!(held.title, "Paymoc.live now");
        assert_eq!(held.body.chars().count(), MAX_BODY_CHARS);
        // An origin the browser could not name is held, and named nowhere.
        assert!(raise(&mut shelf, "null", "", "Who?"));
        let taken = shelf.take();
        assert!(taken.notifications.is_empty());
        assert_eq!(taken.more, 1);
    }

    #[test]
    fn a_private_tab_closed_meanwhile_leaves_nothing_behind() {
        let mut shelf = holding();
        let open = Arc::new(AtomicBool::new(true));
        let closed = Arc::new(AtomicBool::new(true));
        for (view, title) in [(&open, "Open"), (&closed, "Closed")] {
            shelf.raise(
                "https://chat.example",
                String::new(),
                title,
                "",
                Some(Arc::downgrade(view)),
            );
        }
        closed.store(false, Ordering::Release);
        let taken = shelf.take();
        assert_eq!(taken.notifications.len(), 1);
        assert_eq!(taken.notifications[0].title, "Open");
        assert_eq!(taken.more, 0, "not even counted");
    }
}
