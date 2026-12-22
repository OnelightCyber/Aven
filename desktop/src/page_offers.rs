//! What Aven offers beside a page about its forms: to keep a sign-in that
//! was just sent, to make a password, or to fill what is already kept.
//!
//! Pages report through `aven_engine::page_forms`. What they say decides
//! only whether an offer is shown: a password is kept, made or filled when
//! the person says so in the browser's own interface. A sign-in waiting for
//! that answer stays here, in memory, for a few minutes at most; the
//! interface is told the site and the name, never the password. Nothing here
//! is logged.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use aven_core::ids::ItemId;
use aven_core::preferences::{ADDRESSES_OFFER, PASSWORDS_OFFER};
use aven_engine::page_forms::{PageForm, PageFormCall, PageFormReport};
use serde::{Deserialize, Serialize};
use tauri::{Manager, WebviewWindow};
use zeroize::Zeroizing;

use crate::vault::{self, Standing};
use crate::{authorize, CallerPolicy};

/// How long a sign-in that was sent waits for the page to move on. One a
/// click may only have sent is given less.
const SENT_FOR: Duration = Duration::from_secs(90);
const UNSURE_FOR: Duration = Duration::from_secs(15);
/// How long the name given in the first of two steps is remembered.
const STEP_FOR: Duration = Duration::from_secs(5 * 60);
/// How long an offer to keep a sign-in stands before it is forgotten.
const OFFER_FOR: Duration = Duration::from_secs(5 * 60);
const ANSWER_WITHIN: Duration = Duration::from_secs(5);
const MAX_TABS: usize = 256;
/// Sign-ins or addresses named in one offer.
const MAX_CHOICES: usize = 4;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PageOfferKindV1 {
    /// Keep a sign-in the vault does not have.
    Save,
    /// Put a changed password in the sign-in kept.
    Update,
    /// Make a password for a site being joined.
    Make,
    /// Fill a sign-in kept for this site.
    Fill,
    /// Fill an address.
    Address,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, specta::Type)]
pub(crate) struct PageOfferChoiceV1 {
    id: String,
    label: String,
}

/// An offer as the interface shows it. It never holds a password.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, specta::Type)]
pub(crate) struct PageOfferV1 {
    id: u32,
    tab: String,
    kind: PageOfferKindV1,
    site: String,
    /// The name of the sign-in, when it has one.
    name: String,
    choices: Vec<PageOfferChoiceV1>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, specta::Type)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PageOfferAnswerV1 {
    Accept,
    /// Never ask about this site's sign-ins.
    Never,
    Dismiss,
}

/// A sign-in that was sent, waiting to be kept.
struct Sent {
    origin: String,
    name: String,
    secret: Zeroizing<String>,
    sure: bool,
    at: Instant,
}

impl Sent {
    fn stands(&self, now: Instant) -> bool {
        let given = if self.sure { SENT_FOR } else { UNSURE_FOR };
        now.saturating_duration_since(self.at) < given
    }
}

struct Offer {
    view: PageOfferV1,
    profile: String,
    origin: String,
    /// The sign-in an offer to keep one is about.
    sent: Option<Sent>,
    most: u32,
}

#[derive(Default)]
struct Tab {
    /// Counts what happened there: an answer looked up for something older
    /// comes too late.
    turn: u64,
    step: Option<(String, String, Instant)>,
    sent: Option<Sent>,
    offer: Option<Offer>,
}

/// What has to be looked up before anything can be offered.
enum Look {
    Sent(Sent),
    Login,
    New { most: u32 },
    Address,
}

#[derive(Default)]
struct State {
    next: u32,
    tabs: HashMap<ItemId, Tab>,
}

impl State {
    /// Takes in one report. What to look up, and whether an offer left.
    fn hear(&mut self, report: &mut PageFormReport, now: Instant) -> (Option<(u64, Look)>, bool) {
        if matches!(report.form, PageForm::Closed) {
            let left = self.tabs.remove(&report.tab);
            return (None, left.is_some_and(|tab| tab.offer.is_some()));
        }
        if self.tabs.len() >= MAX_TABS && !self.tabs.contains_key(&report.tab) {
            // Tabs whose pages asked for nothing hold nothing worth keeping.
            self.tabs
                .retain(|_, tab| tab.sent.is_some() || tab.offer.is_some() || tab.step.is_some());
            if self.tabs.len() >= MAX_TABS {
                return (None, false);
            }
        }
        let tab = self.tabs.entry(report.tab).or_default();
        tab.turn += 1;
        let keeps = |offer: &Offer| offer.sent.is_some();
        let mut left = false;
        let look = match std::mem::replace(&mut report.form, PageForm::Gone) {
            PageForm::Closed => None,
            PageForm::Ready { secret } => {
                // What was offered about the document before goes with it. An
                // offer to keep a sign-in stays: the site has just moved on.
                left = tab.offer.take_if(|offer| !keeps(offer)).is_some();
                let sent = tab.sent.take().filter(|sent| sent.stands(now));
                // Still asked for a password: the site did not take it.
                sent.filter(|_| !secret).map(Look::Sent)
            }
            PageForm::Name { name } => {
                tab.step = Some((report.origin.clone(), name, now));
                None
            }
            PageForm::Sent { name, secret, sure } => {
                let step = tab.step.take().filter(|(origin, _, at)| {
                    *origin == report.origin && now.saturating_duration_since(*at) < STEP_FOR
                });
                let name = if name.is_empty() {
                    step.map(|(_, name, _)| name).unwrap_or_default()
                } else {
                    name
                };
                left = tab.offer.take().is_some();
                tab.sent = Some(Sent {
                    origin: report.origin.clone(),
                    name,
                    secret,
                    sure,
                    at: now,
                });
                None
            }
            PageForm::Gone => tab
                .sent
                .take()
                .filter(|sent| sent.stands(now) && sent.origin == report.origin)
                .map(Look::Sent),
            PageForm::Login if !tab.offer.as_ref().is_some_and(keeps) => Some(Look::Login),
            PageForm::New { most } if !tab.offer.as_ref().is_some_and(keeps) => {
                Some(Look::New { most })
            }
            PageForm::Address if !tab.offer.as_ref().is_some_and(keeps) => Some(Look::Address),
            PageForm::Login | PageForm::New { .. } | PageForm::Address => None,
        };
        (look.map(|look| (tab.turn, look)), left)
    }

    /// Offers something about the page `tab` shows, unless more has happened
    /// there since it was looked up. A sign-in to keep outlives the pages the
    /// site passes through on its way, and only a newer one takes its place.
    /// The offer's id.
    fn offer(
        &mut self,
        tab: ItemId,
        turn: u64,
        profile: &str,
        origin: &str,
        kind: PageOfferKindV1,
        found: Found,
    ) -> Option<u32> {
        let held = self.tabs.get_mut(&tab).filter(|held| {
            if found.sent.is_some() {
                held.sent.is_none()
            } else {
                held.turn == turn && held.offer.as_ref().is_none_or(|offer| offer.sent.is_none())
            }
        })?;
        self.next = self.next.wrapping_add(1).max(1);
        held.offer = Some(Offer {
            view: PageOfferV1 {
                id: self.next,
                tab: tab.to_string(),
                kind,
                site: vault::host_of(origin),
                name: found
                    .sent
                    .as_ref()
                    .map(|sent| sent.name.chars().take(120).collect())
                    .unwrap_or_default(),
                choices: found
                    .choices
                    .into_iter()
                    .map(|(id, label)| PageOfferChoiceV1 { id, label })
                    .collect(),
            },
            profile: profile.to_owned(),
            origin: origin.to_owned(),
            sent: found.sent,
            most: found.most,
        });
        Some(self.next)
    }

    /// Takes the offer `id` out, with its tab.
    fn take(&mut self, id: u32) -> Option<(ItemId, Offer)> {
        self.tabs.iter_mut().find_map(|(tab, held)| {
            let offer = held.offer.take_if(|offer| offer.view.id == id)?;
            Some((*tab, offer))
        })
    }

    fn views(&self) -> Vec<PageOfferV1> {
        let mut views: Vec<PageOfferV1> = self
            .tabs
            .values()
            .filter_map(|tab| tab.offer.as_ref())
            .map(|offer| offer.view.clone())
            .collect();
        views.sort_by_key(|view| view.id);
        views
    }
}

/// What a look brought back.
#[derive(Default)]
struct Found {
    sent: Option<Sent>,
    choices: Vec<(String, String)>,
    most: u32,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
static APP: OnceLock<(tauri::AppHandle, Arc<aven_engine::WebviewEngine>)> = OnceLock::new();

fn with_state<T>(apply: impl FnOnce(&mut State) -> T) -> T {
    let mut state = STATE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    apply(state.get_or_insert_with(State::default))
}

/// Listens to what pages report from now on.
pub(crate) fn start(app: &tauri::AppHandle, engine: Arc<aven_engine::WebviewEngine>) {
    if APP.set((app.clone(), engine)).is_ok() {
        aven_engine::page_forms::set_sink(heard);
    }
}

/// Asks the page `tab` shows for something, or to be filled. None when it
/// has moved on, or does not answer in time.
async fn ask(tab: ItemId, origin: &str, call: PageFormCall) -> Option<serde_json::Value> {
    let (_, engine) = APP.get()?;
    let (sender, receiver) = tokio::sync::oneshot::channel();
    engine.page_form(tab, origin.to_owned(), call, move |answer| {
        let _ = sender.send(answer);
    });
    tokio::time::timeout(ANSWER_WITHIN, receiver)
        .await
        .ok()?
        .ok()?
}

fn wanted(key: &str) -> bool {
    crate::app_setting(key).is_none_or(|value| value != "false")
}

/// Runs on the UI thread: takes the report in, and looks up elsewhere.
fn heard(mut report: PageFormReport) {
    let Some((app, _)) = APP.get() else {
        return;
    };
    let (look, left) = with_state(|state| state.hear(&mut report, Instant::now()));
    if left {
        announce(app);
    }
    let Some((turn, look)) = look else {
        return;
    };
    let app = app.clone();
    let (tab, profile, origin) = (report.tab, report.profile.to_string(), report.origin);
    tauri::async_runtime::spawn_blocking(move || {
        let origin = match &look {
            Look::Sent(sent) => sent.origin.clone(),
            _ => origin,
        };
        let Some((kind, found)) = look_up(&app, &profile, &origin, look) else {
            return;
        };
        let keeps = found.sent.is_some();
        let offered = with_state(|state| state.offer(tab, turn, &profile, &origin, kind, found));
        let Some(id) = offered else {
            return;
        };
        announce(&app);
        if keeps {
            forget_later(app, id);
        }
    });
}

/// What the vault and the addresses say to offer, if anything. A vault that
/// cannot be opened offers nothing: its page in the settings says why.
fn look_up(
    app: &tauri::AppHandle,
    profile: &str,
    origin: &str,
    look: Look,
) -> Option<(PageOfferKindV1, Found)> {
    let wanted = match look {
        Look::Address => wanted(ADDRESSES_OFFER),
        _ => wanted(PASSWORDS_OFFER),
    };
    if !wanted {
        return None;
    }
    match look {
        Look::Sent(sent) => {
            let standing = vault::weigh_login(app, profile, origin, &sent.name, &sent.secret)
                .ok()
                .flatten()?;
            let kind = match standing {
                Standing::New => PageOfferKindV1::Save,
                Standing::Changed => PageOfferKindV1::Update,
                Standing::Kept => return None,
            };
            Some((
                kind,
                Found {
                    sent: Some(sent),
                    ..Found::default()
                },
            ))
        }
        Look::Login => {
            let choices = vault::logins_for(app, profile, origin, MAX_CHOICES).ok()?;
            (!choices.is_empty()).then_some((
                PageOfferKindV1::Fill,
                Found {
                    choices,
                    ..Found::default()
                },
            ))
        }
        Look::New { most } => {
            // Too short for a password worth making, or a site never asked
            // about.
            if (1..8).contains(&most) || vault::never_asked(app, profile, origin).ok()? {
                return None;
            }
            Some((
                PageOfferKindV1::Make,
                Found {
                    most,
                    ..Found::default()
                },
            ))
        }
        Look::Address => {
            let choices = crate::addresses::offered(app, profile, MAX_CHOICES).ok()?;
            (!choices.is_empty()).then_some((
                PageOfferKindV1::Address,
                Found {
                    choices,
                    ..Found::default()
                },
            ))
        }
    }
}

/// Forgets a sign-in nobody answered about.
fn forget_later(app: tauri::AppHandle, id: u32) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(OFFER_FOR).await;
        if with_state(|state| state.take(id)).is_some() {
            announce(&app);
        }
    });
}

/// Tells the interface what is offered now: data written as JSON, never as
/// code.
fn announce(app: &tauri::AppHandle) {
    let Ok(views) = serde_json::to_string(&with_state(|state| state.views())) else {
        return;
    };
    if let Some(window) = app.get_webview_window(crate::MAIN_LABEL) {
        let _ = window.eval(format!(
            "window.dispatchEvent(new CustomEvent('aven:page-offers',{{detail:{views}}}))"
        ));
    }
}

/// Everything offered now, for an interface that came up after.
#[tauri::command]
#[specta::specta]
pub(crate) fn page_offers(caller: WebviewWindow) -> Vec<PageOfferV1> {
    if !authorize(&caller, CallerPolicy::Main, "page_offers") {
        return Vec::new();
    }
    with_state(|state| state.views())
}

/// The person's answer to the offer `id`, with the sign-in or the address
/// chosen when there are several. False when the page could not be filled,
/// or the offer is no longer there.
#[tauri::command]
#[specta::specta]
pub(crate) async fn page_offer_answer(
    caller: WebviewWindow,
    id: u32,
    answer: PageOfferAnswerV1,
    choice: Option<String>,
) -> Result<bool, String> {
    if !authorize(&caller, CallerPolicy::Main, "page_offer_answer") {
        return Err("denied".to_owned());
    }
    let app = caller.app_handle().clone();
    let Some((tab, offer)) = with_state(|state| state.take(id)) else {
        return Ok(false);
    };
    announce(&app);
    match answer {
        PageOfferAnswerV1::Dismiss => Ok(true),
        PageOfferAnswerV1::Never => {
            let app = app.clone();
            vault::off_thread(move || vault::never_ask(&app, &offer.profile, &offer.origin))
                .await
                .map(|()| true)
        }
        PageOfferAnswerV1::Accept => accept(app, tab, offer, choice).await,
    }
}

async fn accept(
    app: tauri::AppHandle,
    tab: ItemId,
    offer: Offer,
    choice: Option<String>,
) -> Result<bool, String> {
    let Offer {
        view,
        profile,
        origin,
        sent,
        most,
    } = offer;
    // Only what was offered can be chosen.
    let chosen = || {
        choice
            .filter(|choice| view.choices.iter().any(|offered| offered.id == *choice))
            .ok_or("not offered".to_owned())
    };
    match view.kind {
        PageOfferKindV1::Save | PageOfferKindV1::Update => {
            let Some(sent) = sent else {
                return Ok(false);
            };
            vault::off_thread(move || {
                vault::keep_sent_login(&app, &profile, &sent.origin, &sent.name, &sent.secret)
            })
            .await
            .map(|()| true)
        }
        PageOfferKindV1::Make => {
            let secret = vault::password_for_site(most)?;
            let name = ask(tab, &origin, PageFormCall::Name)
                .await
                .and_then(|name| name.as_str().map(str::to_owned))
                .unwrap_or_default();
            let call = PageFormCall::Password(secret.clone());
            if !filled(ask(tab, &origin, call).await) {
                return Ok(false);
            }
            // Kept at once: a site that is joined without Aven noticing
            // would otherwise have a password nobody knows.
            vault::off_thread(move || {
                vault::keep_made_login(&app, &profile, &origin, &name, &secret)
            })
            .await
            .map(|()| true)
        }
        PageOfferKindV1::Fill => {
            let chosen = chosen()?;
            vault::off_thread(move || vault::fill_in_front(&app, &profile, &chosen)).await
        }
        PageOfferKindV1::Address => {
            let chosen = chosen()?;
            let address =
                vault::off_thread(move || crate::addresses::as_json(&app, &profile, &chosen))
                    .await?;
            let call = PageFormCall::Address(address);
            Ok(filled(ask(tab, &origin, call).await))
        }
    }
}

fn filled(answer: Option<serde_json::Value>) -> bool {
    answer.and_then(|answer| answer.as_bool()) == Some(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use aven_core::ids::ProfileId;

    const SITE: &str = "https://site.example";

    struct Page {
        state: State,
        tab: ItemId,
        profile: ProfileId,
        now: Instant,
    }

    impl Page {
        fn new() -> Self {
            Self {
                state: State::default(),
                tab: ItemId::generate(),
                profile: ProfileId::generate(),
                now: Instant::now(),
            }
        }
        fn says_at(&mut self, origin: &str, form: PageForm) -> Option<(u64, Look)> {
            let mut report = PageFormReport {
                tab: self.tab,
                profile: self.profile,
                origin: origin.to_owned(),
                form,
            };
            self.state.hear(&mut report, self.now).0
        }
        fn says(&mut self, form: PageForm) -> Option<(u64, Look)> {
            self.says_at(SITE, form)
        }
        fn sends(&mut self, name: &str, sure: bool) {
            let look = self.says(PageForm::Sent {
                name: name.into(),
                secret: Zeroizing::new("hunter2".into()),
                sure,
            });
            assert!(
                look.is_none(),
                "nothing is offered before the site moves on"
            );
        }
        fn later(&mut self, by: Duration) {
            self.now += by;
        }
    }

    fn name_of(look: Option<(u64, Look)>) -> Option<String> {
        match look?.1 {
            Look::Sent(sent) => Some(sent.name.clone()),
            _ => None,
        }
    }

    #[test]
    fn a_sign_in_is_looked_up_once_the_site_moved_on() {
        let mut page = Page::new();
        page.sends("me", true);
        assert_eq!(
            name_of(page.says(PageForm::Ready { secret: false })).as_deref(),
            Some("me")
        );
        assert!(page.says(PageForm::Ready { secret: false }).is_none());
        // Without a new page: its field went away.
        page.sends("you", false);
        assert_eq!(name_of(page.says(PageForm::Gone)).as_deref(), Some("you"));
        assert!(page.says(PageForm::Gone).is_none());
    }

    #[test]
    fn a_sign_in_the_site_refused_or_that_took_too_long_is_forgotten() {
        let mut page = Page::new();
        page.sends("me", true);
        assert!(page.says(PageForm::Ready { secret: true }).is_none());
        assert!(page.says(PageForm::Ready { secret: false }).is_none());
        page.sends("me", true);
        page.later(SENT_FOR);
        assert!(page.says(PageForm::Ready { secret: false }).is_none());
        // A click that may not have sent anything counts for less long.
        page.sends("me", false);
        page.later(UNSURE_FOR);
        assert!(page.says(PageForm::Ready { secret: false }).is_none());
        // Another site cannot say this one's field went away.
        page.sends("me", true);
        assert!(page
            .says_at("https://other.example", PageForm::Gone)
            .is_none());
    }

    #[test]
    fn a_name_given_first_belongs_to_the_password_that_follows() {
        let mut page = Page::new();
        let step = |page: &mut Page| {
            page.says(PageForm::Name {
                name: "first".into(),
            });
            page.says(PageForm::Ready { secret: true });
        };
        step(&mut page);
        page.sends("", true);
        assert_eq!(name_of(page.says(PageForm::Gone)).as_deref(), Some("first"));
        // Its own name counts more, and an old one or another site's does not.
        step(&mut page);
        page.sends("own", true);
        assert_eq!(name_of(page.says(PageForm::Gone)).as_deref(), Some("own"));
        step(&mut page);
        page.later(STEP_FOR);
        page.sends("", true);
        assert_eq!(name_of(page.says(PageForm::Gone)).as_deref(), Some(""));
        page.says_at(
            "https://other.example",
            PageForm::Name {
                name: "other".into(),
            },
        );
        page.sends("", true);
        assert_eq!(name_of(page.says(PageForm::Gone)).as_deref(), Some(""));
    }

    fn offer(page: &mut Page, turn: u64, kind: PageOfferKindV1, sent: bool) -> Option<u32> {
        let found = Found {
            sent: sent.then(|| Sent {
                origin: SITE.into(),
                name: "me".into(),
                secret: Zeroizing::new("hunter2".into()),
                sure: true,
                at: page.now,
            }),
            ..Found::default()
        };
        page.state.offer(page.tab, turn, "01ABC", SITE, kind, found)
    }

    #[test]
    fn an_offer_about_a_field_goes_with_its_page_and_one_to_keep_stays() {
        let mut page = Page::new();
        let (turn, _) = page.says(PageForm::Login).expect("a look");
        offer(&mut page, turn, PageOfferKindV1::Fill, false).expect("offered");
        assert_eq!(page.state.views().len(), 1);
        page.says(PageForm::Ready { secret: true });
        assert!(page.state.views().is_empty());

        page.sends("me", true);
        let (turn, _) = page.says(PageForm::Gone).expect("a look");
        let id = offer(&mut page, turn, PageOfferKindV1::Save, true).expect("offered");
        page.says(PageForm::Ready { secret: false });
        // Nor does a field the person then stops at take its place.
        assert!(page.says(PageForm::Login).is_none());
        assert_eq!(page.state.views()[0].id, id);
        page.says(PageForm::Closed);
        assert!(page.state.views().is_empty());
        assert!(page.state.take(id).is_none());
    }

    #[test]
    fn a_look_that_comes_back_late_offers_nothing() {
        let mut page = Page::new();
        let (turn, _) = page.says(PageForm::Login).expect("a look");
        page.says(PageForm::Ready { secret: false });
        assert!(offer(&mut page, turn, PageOfferKindV1::Fill, false).is_none());
        let (turn, _) = page.says(PageForm::Login).expect("a look");
        page.says(PageForm::Closed);
        assert!(offer(&mut page, turn, PageOfferKindV1::Fill, false).is_none());
    }

    #[test]
    fn a_sign_in_is_still_offered_after_pages_passed_through_on_the_way() {
        let mut page = Page::new();
        page.sends("me", true);
        let (turn, _) = page
            .says(PageForm::Ready { secret: false })
            .expect("a look");
        // The site sends the browser on before the vault has answered, and
        // the page it ends at has a field of its own.
        page.says(PageForm::Ready { secret: false });
        let (field, _) = page.says(PageForm::Login).expect("a look");
        let id = offer(&mut page, turn, PageOfferKindV1::Save, true).expect("offered");
        assert!(offer(&mut page, field, PageOfferKindV1::Fill, false).is_none());
        assert_eq!(page.state.views()[0].id, id);
        // A newer sign-in is the one to ask about.
        page.sends("you", true);
        assert!(offer(&mut page, turn, PageOfferKindV1::Save, true).is_none());
    }

    #[test]
    fn an_offer_is_answered_once_and_shows_no_password() {
        let mut page = Page::new();
        page.sends("me", true);
        let (turn, _) = page.says(PageForm::Gone).expect("a look");
        let id = offer(&mut page, turn, PageOfferKindV1::Save, true).expect("offered");
        let shown = serde_json::to_string(&page.state.views()).expect("json");
        assert!(shown.contains("\"me\"") && !shown.contains("hunter2"));
        let (tab, taken) = page.state.take(id).expect("the offer");
        assert_eq!(tab, page.tab);
        assert_eq!(taken.sent.expect("its sign-in").secret.as_str(), "hunter2");
        assert!(page.state.take(id).is_none());
    }

    #[test]
    fn tabs_are_bounded_and_idle_ones_make_room() {
        let mut state = State::default();
        let profile = ProfileId::generate();
        let mut say = |form: PageForm| {
            let mut report = PageFormReport {
                tab: ItemId::generate(),
                profile,
                origin: SITE.into(),
                form,
            };
            state.hear(&mut report, Instant::now());
            state.tabs.len()
        };
        for _ in 0..MAX_TABS * 2 {
            assert!(say(PageForm::Ready { secret: false }) <= MAX_TABS);
        }
        for _ in 0..MAX_TABS * 2 {
            assert!(say(PageForm::Name { name: "me".into() }) <= MAX_TABS);
        }
    }

    #[test]
    fn only_a_page_that_says_so_was_filled() {
        assert!(filled(Some(serde_json::json!(true))));
        for answer in [
            None,
            Some(serde_json::json!(false)),
            Some(serde_json::json!("true")),
        ] {
            assert!(!filled(answer));
        }
    }
}
