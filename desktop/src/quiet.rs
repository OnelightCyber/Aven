//! What waits while a game is in front: the downloads under way, and
//! notifications, Aven's own and those of web pages. Notifications wait for a
//! broadcast too (streamer mode), and come only once neither holds.
//!
//! Everything held is in memory, bounded, and goes with Aven.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use aven_engine::held_notifications::{self, HeldNotifications};

pub(crate) const DOWNLOADS: &str = "performance.game-downloads";
pub(crate) const NOTIFICATIONS: &str = "performance.game-notifications";

/// How long after the game leaves the front it counts as gone: a look at
/// another window and back is shorter.
const AFTER_GAME: Duration = Duration::from_secs(30);

/// Up to this many held notifications come one by one; more come as one.
const ONE_BY_ONE: usize = 3;
/// How many sites the summary names.
const NAMED: usize = 4;
/// Aven's own that are kept; a newer one on the same subject replaces it.
const MAX_OWN: usize = 16;

/// What waits for the game in front.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Waits {
    pub downloads: bool,
    pub notifications: bool,
}

impl Waits {
    fn and(self, chosen: Self) -> Self {
        Self {
            downloads: self.downloads && chosen.downloads,
            notifications: self.notifications && chosen.notifications,
        }
    }
}

/// What has waited since a game came to the front.
#[derive(Default)]
pub(crate) struct Game {
    waits: Waits,
    left: Option<Instant>,
}

impl Game {
    /// `in_front` is what the game in front asks for, by its profile, and
    /// `chosen` what the person lets wait at all: taking that back counts at
    /// once, game or not.
    pub(crate) fn look(&mut self, in_front: Option<Waits>, chosen: Waits, now: Instant) -> Waits {
        self.waits = match in_front {
            Some(asked) => {
                self.left = None;
                asked.and(chosen)
            }
            None => {
                let left = *self.left.get_or_insert(now);
                if now.duration_since(left) >= AFTER_GAME {
                    Waits::default()
                } else {
                    self.waits.and(chosen)
                }
            }
        };
        self.waits
    }
}

/// One of Aven's own notifications, as `focus_alerts` was given it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Own {
    identifier: String,
    title: String,
    body: String,
}

/// A notification to post. `site` is the web page's, when one raised it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Toast {
    identifier: String,
    title: String,
    body: String,
    site: Option<String>,
}

static GAME: AtomicBool = AtomicBool::new(false);
static GAME_DOWNLOADS: AtomicBool = AtomicBool::new(false);
static OWN: Mutex<Vec<Own>> = Mutex::new(Vec::new());
/// Numbers what pages raised, so one never replaces another.
static POSTED: AtomicU64 = AtomicU64::new(0);

/// Whether downloads are being held for a game, as the shell was last told.
pub(crate) fn holds_downloads() -> bool {
    GAME_DOWNLOADS.load(Ordering::Acquire)
}

pub(crate) fn told_downloads(held: bool) {
    GAME_DOWNLOADS.store(held, Ordering::Release);
}

/// Whether anything holds notifications back right now.
fn holding() -> bool {
    GAME.load(Ordering::Acquire) || crate::streamer::in_force()
}

fn put(own: &mut Vec<Own>, notification: Own) {
    own.retain(|held| held.identifier != notification.identifier);
    if own.len() >= MAX_OWN {
        own.remove(0);
    }
    own.push(notification);
}

/// Keeps one of Aven's own notifications for later. False when nothing holds
/// them back, and it should be posted now.
pub(crate) fn keep(identifier: &str, title: &str, body: &str) -> bool {
    if !holding() {
        return false;
    }
    put(
        &mut OWN.lock().unwrap_or_else(PoisonError::into_inner),
        Own {
            identifier: identifier.to_owned(),
            title: title.to_owned(),
            body: body.to_owned(),
        },
    );
    true
}

/// Called at every look of the game watch: says whether notifications wait,
/// and posts what did once nothing holds them any more.
pub(crate) fn settle(game: bool) {
    GAME.store(game, Ordering::Release);
    let hold = holding();
    held_notifications::hold(hold);
    if hold {
        return;
    }
    let own = std::mem::take(&mut *OWN.lock().unwrap_or_else(PoisonError::into_inner));
    for toast in deliver(own, held_notifications::take()) {
        crate::focus_alerts::post(
            &toast.identifier,
            &toast.title,
            &toast.body,
            toast.site.as_deref(),
        );
    }
}

/// What is posted for what was held: each on its own while they are few, one
/// that says how many and from where when they are not.
fn deliver(own: Vec<Own>, pages: HeldNotifications) -> Vec<Toast> {
    let count = own.len() + pages.notifications.len() + pages.more;
    if count == 0 {
        return Vec::new();
    }
    if count <= ONE_BY_ONE && pages.more == 0 {
        let own = own.into_iter().map(|held| Toast {
            identifier: held.identifier,
            title: held.title,
            body: held.body,
            site: None,
        });
        let pages = pages.notifications.into_iter().map(|held| Toast {
            identifier: format!("app.aven.page.{}", POSTED.fetch_add(1, Ordering::Relaxed)),
            title: if held.title.is_empty() {
                held.site.clone()
            } else {
                held.title
            },
            body: held.body,
            site: Some(held.site),
        });
        return own.chain(pages).collect();
    }
    let mut from: Vec<(String, usize)> = Vec::new();
    let own = own.iter().map(|_| "Aven");
    let pages = pages.notifications.iter().map(|held| held.site.as_str());
    for name in own.chain(pages) {
        match from.iter_mut().find(|(known, _)| known == name) {
            Some((_, times)) => *times += 1,
            None => from.push((name.to_owned(), 1)),
        }
    }
    // Most first; the order they came in settles a tie.
    from.sort_by_key(|(_, times)| std::cmp::Reverse(*times));
    let mut names: Vec<_> = from
        .iter()
        .take(NAMED)
        .map(|(name, times)| format!("{name} ({times})"))
        .collect();
    if from.len() > NAMED {
        names.push("\u{2026}".to_owned());
    }
    vec![Toast {
        identifier: "app.aven.held".into(),
        title: crate::menu_text::message(
            "native_held_notifications",
            "Notifications that waited: {count}",
        )
        .replace("{count}", &count.to_string()),
        body: names.join(", "),
        site: None,
    }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use aven_engine::held_notifications::PageNotification;

    const BOTH: Waits = Waits {
        downloads: true,
        notifications: true,
    };
    const NONE: Waits = Waits {
        downloads: false,
        notifications: false,
    };

    fn at(start: Instant, seconds: u64) -> Instant {
        start + Duration::from_secs(seconds)
    }

    #[test]
    fn a_short_look_away_from_the_game_changes_nothing() {
        let start = Instant::now();
        let mut game = Game::default();
        assert_eq!(game.look(None, BOTH, start), NONE, "no game yet");
        assert_eq!(game.look(Some(BOTH), BOTH, at(start, 60)), BOTH);
        for away in [63, 70, 90] {
            assert_eq!(game.look(None, BOTH, at(start, away)), BOTH, "{away}");
        }
        // Back in time: the wait starts again from the next time it leaves.
        assert_eq!(game.look(Some(BOTH), BOTH, at(start, 91)), BOTH);
        assert_eq!(game.look(None, BOTH, at(start, 100)), BOTH);
        assert_eq!(game.look(None, BOTH, at(start, 129)), BOTH);
        assert_eq!(game.look(None, BOTH, at(start, 130)), NONE, "gone");
        assert_eq!(game.look(None, BOTH, at(start, 500)), NONE);
        assert_eq!(game.look(Some(BOTH), BOTH, at(start, 501)), BOTH, "again");
    }

    #[test]
    fn a_switch_turned_off_counts_at_once_and_only_for_its_own_part() {
        let start = Instant::now();
        let downloads = Waits {
            downloads: true,
            notifications: false,
        };
        let notifications = Waits {
            downloads: false,
            notifications: true,
        };
        let mut game = Game::default();
        assert_eq!(game.look(Some(BOTH), downloads, start), downloads);
        assert_eq!(game.look(Some(BOTH), BOTH, at(start, 3)), BOTH);
        assert_eq!(
            game.look(None, notifications, at(start, 6)),
            notifications,
            "taken back while the game is out of sight"
        );
        assert_eq!(
            game.look(None, BOTH, at(start, 9)),
            notifications,
            "put back, it waits for the next game"
        );
        // A game at full speed lets downloads go on.
        assert_eq!(
            game.look(Some(notifications), BOTH, at(start, 12)),
            notifications
        );
        assert_eq!(game.look(Some(BOTH), NONE, at(start, 15)), NONE);
    }

    fn page(site: &str, title: &str) -> PageNotification {
        PageNotification {
            site: site.into(),
            title: title.into(),
            body: "Body".into(),
        }
    }

    fn own(identifier: &str, title: &str) -> Own {
        Own {
            identifier: identifier.into(),
            title: title.into(),
            body: "Body".into(),
        }
    }

    #[test]
    fn a_few_come_one_by_one_and_a_pages_says_whose_it_is() {
        assert!(deliver(Vec::new(), HeldNotifications::default()).is_empty());
        let toasts = deliver(
            vec![own("app.aven.focus", "Focus complete")],
            HeldNotifications {
                notifications: vec![page("chat.example", "Hello"), page("mail.example", "")],
                more: 0,
            },
        );
        let said: Vec<_> = toasts
            .iter()
            .map(|toast| (toast.title.as_str(), toast.site.as_deref()))
            .collect();
        assert_eq!(
            said,
            [
                ("Focus complete", None),
                ("Hello", Some("chat.example")),
                ("mail.example", Some("mail.example")),
            ]
        );
        assert_eq!(toasts[0].identifier, "app.aven.focus");
        assert_ne!(toasts[1].identifier, toasts[2].identifier);
    }

    #[test]
    fn many_come_as_one_that_says_how_many_and_from_where() {
        let mut notifications = vec![page("mail.example", "Private subject")];
        notifications.extend((0..3).map(|_| page("chat.example", "Private words")));
        let toasts = deliver(
            vec![own("app.aven.focus", "Focus complete")],
            HeldNotifications {
                notifications,
                more: 7,
            },
        );
        assert_eq!(toasts.len(), 1);
        assert_eq!(toasts[0].title, "Notifications that waited: 12");
        assert_eq!(
            toasts[0].body,
            "chat.example (3), Aven (1), mail.example (1)"
        );
        let crowd = HeldNotifications {
            notifications: (0..9)
                .map(|n| page(&format!("s{n}.example"), "Hi"))
                .collect(),
            more: 0,
        };
        let body = deliver(Vec::new(), crowd).remove(0).body;
        assert_eq!(
            body,
            "s0.example (1), s1.example (1), s2.example (1), s3.example (1), \u{2026}"
        );
    }

    #[test]
    fn avens_own_are_kept_once_a_subject_and_bounded() {
        let mut held = Vec::new();
        put(&mut held, own("app.aven.focus", "Time for a break"));
        put(&mut held, own("app.aven.work.1", "Work needs you"));
        put(&mut held, own("app.aven.focus", "Back to focus"));
        let titles: Vec<_> = held.iter().map(|held| held.title.as_str()).collect();
        assert_eq!(titles, ["Work needs you", "Back to focus"]);
        for n in 0..100 {
            put(
                &mut held,
                own(&format!("app.aven.work.{n}"), "Work needs you"),
            );
        }
        assert_eq!(held.len(), MAX_OWN);
    }

    #[test]
    fn both_reasons_must_be_gone_before_anything_comes() {
        // Streamer mode is off in a test run: only the game holds here.
        GAME.store(true, Ordering::Release);
        assert!(keep("app.aven.test", "Held", ""));
        GAME.store(false, Ordering::Release);
        assert!(!keep("app.aven.test", "Shown", ""));
        assert_eq!(
            std::mem::take(&mut *OWN.lock().unwrap()),
            [Own {
                identifier: "app.aven.test".into(),
                title: "Held".into(),
                body: String::new(),
            }]
        );
        let source = include_str!("quiet.rs");
        assert!(source.contains("GAME.load(Ordering::Acquire) || crate::streamer::in_force()"));
    }
}
