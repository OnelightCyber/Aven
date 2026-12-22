//! A page the engine found to be holding the person. It has already lost the
//! screen and its dialogs; what is left is to say so on its tab's card and to
//! take the person out when they ask.
//!
//! Leaving never goes through the page: its history may be flooded and its
//! script may refuse. The view is closed, and the last page of another site
//! opens in a fresh one.

use super::*;
use aven_core::item::PageRequest;
use std::time::{Duration, Instant};
use url::Url;

/// Pages of other sites a tab remembers.
const MAX_PLACES: usize = 8;
/// A page back this soon after it was left was led to by the page the person
/// was taken to, so the next time goes further.
const LED_BACK: Duration = Duration::from_secs(60);
/// How often a view being closed is looked at, and how long it is waited for.
const LOOK_AGAIN: Duration = Duration::from_millis(25);
const GONE_BY: Duration = Duration::from_secs(4);

/// Where a tab was before the site it is on: the last page of each site, the
/// latest at the end. In memory only.
#[derive(Default)]
struct Trail {
    behind: Vec<Url>,
    left: Option<Left>,
    /// The page to open once the view just closed is gone, and until when
    /// that is waited for.
    next: Option<(Url, Instant)>,
}

struct Left {
    at: Instant,
    /// The site left, whose page is no place to go back to.
    from: Option<String>,
    to: String,
}

/// The trails of the tabs that are open.
#[derive(Default)]
pub(super) struct Trails(std::collections::HashMap<ItemId, Trail>);

impl Trail {
    fn moved(&mut self, from: &Url, to: &Url) {
        let (Some(here), Some(there)) = (super::time::site_of(from), super::time::site_of(to))
        else {
            return;
        };
        if here == there {
            return;
        }
        // Back at the site before this one.
        if self
            .behind
            .last()
            .is_some_and(|last| super::time::site_of(last).as_deref() == Some(&*there))
        {
            self.behind.pop();
            return;
        }
        if let Some(left) = &mut self.left {
            if left.from.as_deref() == Some(&*here) {
                left.from = None;
                return;
            }
        }
        if self.behind.len() >= MAX_PLACES {
            self.behind.remove(0);
        }
        self.behind.push(from.clone());
    }

    /// The page to go back to from `page`, or none when there is no other
    /// than those that led to it.
    fn leave(&mut self, page: Option<&Url>, now: Instant) -> Option<Url> {
        let led = self
            .left
            .take()
            .filter(|left| now.duration_since(left.at) < LED_BACK)
            .map(|left| left.to);
        let from = page.and_then(super::time::site_of);
        while let Some(place) = self.behind.pop() {
            let Some(site) = super::time::site_of(&place) else {
                continue;
            };
            if led.as_deref() == Some(&*site) || from.as_deref() == Some(&*site) {
                continue;
            }
            self.left = Some(Left {
                at: now,
                from,
                to: site,
            });
            return Some(place);
        }
        None
    }
}

impl Trails {
    /// The tab went from one page to another.
    pub(super) fn moved(&mut self, id: ItemId, from: Option<&Url>, to: &Url) {
        if let Some(from) = from {
            self.0.entry(id).or_default().moved(from, to);
        }
    }

    pub(super) fn forget(&mut self, id: ItemId) {
        self.0.remove(&id);
    }

    pub(super) fn retain(&mut self, open: impl Fn(ItemId) -> bool) {
        self.0.retain(|id, _| open(*id));
    }

    fn leave(&mut self, id: ItemId, page: Option<&Url>, now: Instant) -> Option<Url> {
        self.0.get_mut(&id)?.leave(page, now)
    }

    fn wait(&mut self, id: ItemId, place: Url, until: Instant) {
        self.0.entry(id).or_default().next = Some((place, until));
    }

    fn take_waiting(&mut self) -> Vec<(ItemId, Url, Instant)> {
        self.0
            .iter_mut()
            .filter_map(|(id, trail)| {
                let (place, until) = trail.next.take()?;
                Some((*id, place, until))
            })
            .collect()
    }
}

impl Shell {
    /// The engine says the tab's page holds the person, or that it no longer
    /// shows it.
    pub(super) fn on_page_holding(&mut self, id: ItemId, holding: bool) {
        if !holding {
            if self.holding_shown(id) {
                let _ = self.items.take_page_request(id);
                self.project_tab(id);
            }
            return;
        }
        if !self.scam_guard || !self.items.tab(id).is_some_and(TabState::has_view) {
            return;
        }
        // Asking to sign in, over and over, is one more way to hold someone.
        self.refuse_http_auth(id);
        if self.replace_page_request(id, PageRequest::Holding) {
            self.project_tab(id);
        }
    }

    fn holding_shown(&self, id: ItemId) -> bool {
        self.items
            .tab(id)
            .and_then(|tab| tab.page_request.as_deref())
            .is_some_and(|request| matches!(request, PageRequest::Holding))
    }

    /// The site a held tab may be told to trust: never one seen in a private
    /// window, which leaves nothing behind.
    pub(super) fn trustable_site(&self, id: ItemId) -> Option<String> {
        let profile = self.profile_of_item(id)?;
        if self
            .profiles
            .get(profile)
            .is_none_or(|profile| profile.kind == ProfileKind::Incognito)
        {
            return None;
        }
        self.items
            .tab(id)?
            .url
            .as_ref()?
            .host_str()
            .map(str::to_owned)
    }

    /// Adds the held page's site to the ones that are not watched. False when
    /// it could not be kept.
    pub(super) fn trust_holding_site(&mut self, id: ItemId) -> bool {
        let Some(site) = self.trustable_site(id) else {
            return false;
        };
        let mut sites = self.scam_trusted.hosts().to_vec();
        sites.push(site);
        self.operation_set_app_setting(
            aven_core::scam_guard::TRUSTED_SETTING.into(),
            sites.join("\n"),
        )
        .outcome
            != OperationOutcome::Rejected
    }

    /// The person stays: the page has its dialogs and its screen back until
    /// they leave its site.
    pub(super) fn stay_on_holding_page(&mut self, id: ItemId) -> OperationDisposition {
        match self.engine.leave_page_alone(id) {
            NativeDispatch::Rejected | NativeDispatch::Unsupported => operation_result(
                OperationOutcome::Rejected,
                OperationReason::NativeDispatchRejected,
            ),
            _ => operation_result(OperationOutcome::Applied, OperationReason::MutationApplied),
        }
    }

    /// Goes back to the last page from another site, or closes the tab when
    /// it has shown no other.
    pub(super) fn leave_holding_page(&mut self, id: ItemId) -> OperationDisposition {
        let page = self.items.tab(id).and_then(|tab| tab.url.clone());
        let Some(place) = self.trails.leave(id, page.as_ref(), Instant::now()) else {
            return self.operation_close(id);
        };
        self.forget_content_fullscreen(id);
        self.forget_tab_media(id);
        self.cancel_page_permission_for_item(id);
        self.forget_page_permission_documents_of_item(id);
        self.cancel_pending_presentation(id);
        self.cancel_discard_probe(id);
        self.trails.wait(id, place, Instant::now() + GONE_BY);
        let effects = self.items.hibernate(id);
        let native = self.commit(effects);
        self.reopen_left_tabs();
        mutation_result(native)
    }

    /// Opens the page before in each tab whose held view is gone. Past the
    /// wait it is opened all the same: the tab then says that it could not be,
    /// with the way to try again.
    pub(super) fn reopen_left_tabs(&mut self) {
        let now = Instant::now();
        for (id, place, until) in self.trails.take_waiting() {
            // Closed meanwhile, or already on another page.
            if self.items.tab(id).is_none_or(TabState::has_view) {
                continue;
            }
            if now < until && !self.engine.view_is_gone(id) {
                self.trails.wait(id, place, until);
                if let Some(queue) = &self.self_queue {
                    queue.schedule_view_capacity(id, now + LOOK_AGAIN);
                }
                continue;
            }
            let effects = self.items.navigate(id, place.as_str());
            self.commit(effects);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(url: &str) -> Url {
        Url::parse(url).expect("a page")
    }

    /// A tab that went through `pages`, and the last of them.
    fn visited(pages: &[&str]) -> (Trail, Url) {
        let mut trail = Trail::default();
        let mut here = page(pages[0]);
        for next in &pages[1..] {
            let next = page(next);
            trail.moved(&here, &next);
            here = next;
        }
        (trail, here)
    }

    #[test]
    fn leaving_goes_to_the_last_page_of_another_site() {
        let (mut trail, here) = visited(&[
            "https://example.org/",
            "https://news.example.org/story",
            "https://a.example.com/",
            "https://b.example.com/screen#1",
        ]);
        assert_eq!(
            trail.leave(Some(&here), Instant::now()),
            Some(page("https://news.example.org/story"))
        );
    }

    #[test]
    fn a_tab_that_showed_nothing_else_has_nowhere_to_go() {
        let (mut trail, here) = visited(&["https://a.example.com/", "https://b.example.com/"]);
        assert_eq!(trail.leave(Some(&here), Instant::now()), None);
        // Neither a blank page nor a file is a place on another site.
        let (mut trail, here) = visited(&["about:blank", "https://a.example.com/"]);
        assert_eq!(trail.leave(Some(&here), Instant::now()), None);
    }

    #[test]
    fn a_page_that_led_back_to_the_scam_is_not_gone_back_to_twice() {
        let (mut trail, scam) = visited(&[
            "https://news.example/story",
            "https://ads.test/go",
            "https://scam.test/",
        ]);
        let now = Instant::now();
        let ads = trail.leave(Some(&scam), now).expect("the page before");
        assert_eq!(ads, page("https://ads.test/go"));
        // It sends the person to another copy of the same screen.
        trail.moved(&scam, &ads);
        let copy = page("https://other-scam.test/");
        trail.moved(&ads, &copy);
        assert_eq!(
            trail.leave(Some(&copy), now + Duration::from_secs(5)),
            Some(page("https://news.example/story"))
        );
        // And the one after that has no place left but to close.
        trail.moved(&copy, &page("https://news.example/story"));
        trail.moved(&page("https://news.example/story"), &copy);
        assert_eq!(trail.leave(Some(&copy), now + Duration::from_secs(9)), None);
    }

    #[test]
    fn going_back_shortens_the_trail_and_a_long_one_stays_short() {
        let (mut trail, here) = visited(&[
            "https://one.test/",
            "https://two.test/",
            "https://three.test/",
            "https://two.test/",
        ]);
        assert_eq!(
            trail.leave(Some(&here), Instant::now()),
            Some(page("https://one.test/"))
        );
        let mut trail = Trail::default();
        for step in 0..100 {
            trail.moved(
                &page(&format!("https://site{step}.test/")),
                &page(&format!("https://site{}.test/", step + 1)),
            );
        }
        assert_eq!(trail.behind.len(), MAX_PLACES);
    }
}
