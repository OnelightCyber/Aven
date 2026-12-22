//! What the person does with the page in front from Aven's own controls: a
//! picture of it, and its article shown alone. The shell picks the page and
//! says where it stands; the engine does the rest, and what a page holds
//! never comes through here, but for the picture the person asked for.

use super::*;
use crate::api::PageShot;
use aven_core::reader_mode::{Action, Look, State};
use aven_core::screenshot::{site_of, Area, Moment, Refusal};
use chrono::{Datelike as _, Timelike as _};

fn now() -> Moment {
    let now = chrono::Local::now();
    Moment {
        year: now.year(),
        month: now.month(),
        day: now.day(),
        hour: now.hour(),
        minute: now.minute(),
        second: now.second(),
    }
}

impl Shell {
    /// The web page the person is looking at, or why there is none.
    fn page_looked_at(&self) -> Result<ItemId, Refusal> {
        // Focus shuts the page's site: what is looked at is Aven's own.
        if self.focus_covers() {
            return Err(Refusal::NoPage);
        }
        if let Some((id, _)) = self.page_in_front() {
            let shows = self.items.tab(id).is_some_and(TabState::shows_page);
            return shows.then_some(id).ok_or(Refusal::NoPage);
        }
        let asleep = self
            .windows
            .focused()
            .and_then(|window| window.active)
            .filter(|_| self.active_browser_page().is_none())
            .filter(|id| self.item_in_focused_scope(*id))
            .and_then(|id| self.items.tab(id))
            .is_some_and(|tab| {
                tab.content == aven_core::item::TabContent::Web
                    && tab.url.is_some()
                    && !tab.has_view()
            });
        Err(if asleep {
            Refusal::Asleep
        } else {
            Refusal::NoPage
        })
    }

    pub(super) fn take_screenshot(
        &self,
        area: Area,
        reply: std::sync::mpsc::SyncSender<Result<PageShot, Refusal>>,
    ) {
        let asked = self.page_looked_at().and_then(|id| {
            // A page in full screen stands over everything, the picture's
            // own controls included.
            if self.content_fullscreen().is_some() {
                return Err(Refusal::FullScreen);
            }
            let place = self.page_place(id).ok_or(Refusal::NoPage)?;
            let profile = self.windows.focused().ok_or(Refusal::NoPage)?.profile;
            let site = self
                .items
                .tab(id)
                .and_then(|tab| tab.url.as_ref())
                .map(site_of)
                .unwrap_or_default();
            Ok((id, place, profile, site))
        });
        let (id, place, profile, site) = match asked {
            Ok(asked) => asked,
            Err(refusal) => {
                let _ = reply.send(Err(refusal));
                return;
            }
        };
        let private = self.incognito_profile(profile);
        self.engine.take_screenshot(
            id,
            area,
            Box::new(move |taken| {
                let _ = reply.send(taken.map(|picture| PageShot {
                    picture,
                    place,
                    site,
                    profile,
                    private,
                    at: now(),
                }));
            }),
        );
    }

    pub(super) fn reader_mode(
        &self,
        action: Action,
        close: String,
        reply: std::sync::mpsc::SyncSender<State>,
    ) {
        let Ok(id) = self.page_looked_at() else {
            let _ = reply.send(State::Unavailable);
            return;
        };
        let look = Look::read(|key| self.store.app_setting(key));
        self.engine.reader_mode(
            id,
            action,
            look,
            close,
            Box::new(move |state| {
                let _ = reply.send(state);
            }),
        );
    }

    /// Sets the articles shown the way the person just chose. The value is
    /// the one being stored: the store may not answer with it yet.
    pub(super) fn apply_reader_setting(&self, key: &str, value: &str) {
        if Look::is_made_of(key) {
            self.engine.set_reader_look(Look::read(|name| {
                if name == key {
                    Some(value.to_owned())
                } else {
                    self.store.app_setting(name)
                }
            }));
        }
    }
}
