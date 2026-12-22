use super::*;
use crate::PageRequestDecision;
use aven_core::http_auth::HttpAuthPrompt;
use aven_ipc::PageRequestView;

const STORY: &str = "https://news.example.org/story";
const SCAM: &str = "https://alert.example.com/screen";

fn request(screen: &Screen, id: ItemId) -> Option<PageRequestView> {
    last(screen)
        .tabs
        .into_iter()
        .find(|tab| tab.id == id.to_string())
        .and_then(|tab| tab.page_request)
}

fn holding(shell: &mut Shell, id: ItemId, holding: bool) {
    shell.handle(Command::Engine(EngineEvent::PageHolding { id, holding }));
}

fn answer(shell: &mut Shell, id: ItemId, decision: PageRequestDecision) {
    let request = shown_serial(shell, id);
    shell.handle(Command::AnswerPageRequest {
        id,
        request,
        decision,
    });
}

/// A tab that went from a story to a page that then held the person.
fn held() -> (Shell, Arc<FakeEngine>, Screen, ItemId, Arc<FakeStore>) {
    let store = Arc::new(FakeStore::default());
    let (mut shell, engine, screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    let id = active_id(&screen);
    navigate_and_commit(&mut shell, id, STORY);
    present_committed(&mut shell, id, STORY);
    commit_url(&mut shell, id, SCAM);
    holding(&mut shell, id, true);
    (shell, engine, screen, id, store)
}

fn card() -> Option<PageRequestView> {
    Some(PageRequestView::Holding {
        site: Some("alert.example.com".into()),
    })
}

#[test]
fn leaving_opens_the_page_before_in_a_fresh_view() {
    let (mut shell, engine, screen, id, _) = held();
    assert_eq!(request(&screen, id), card());
    let before = engine.calls().len();
    answer(&mut shell, id, PageRequestDecision::Allow);
    let calls = engine.calls().split_off(before);
    let close = calls.iter().position(|call| *call == format!("close {id}"));
    let open = calls
        .iter()
        .position(|call| call.starts_with("create") && call.contains(STORY));
    assert!(close.is_some() && close < open, "{calls:?}");
    // Never by asking the page's own history.
    assert!(!calls.iter().any(|call| call.starts_with("back")));
    assert_eq!(request(&screen, id), None);
    assert_eq!(active_id(&screen), id);
}

#[test]
fn the_page_before_waits_for_the_held_view_to_be_gone() {
    use std::sync::atomic::Ordering::Release;
    let (mut shell, engine, screen, id, _) = held();
    let opened = || {
        let calls = engine.calls();
        let opens = |call: &&String| call.starts_with("create") && call.contains(STORY);
        calls.iter().filter(opens).count()
    };
    let before = opened();
    engine.views_linger.store(true, Release);
    answer(&mut shell, id, PageRequestDecision::Allow);
    assert!(engine.calls().contains(&format!("close {id}")));
    shell.handle(Command::ViewCapacityRetry(id));
    assert_eq!(opened(), before);
    assert_eq!(request(&screen, id), None);

    engine.views_linger.store(false, Release);
    shell.handle(Command::ViewCapacityRetry(id));
    assert_eq!(opened(), before + 1);
    // Once: looking again does not open it a second time.
    shell.handle(Command::ViewCapacityRetry(id));
    assert_eq!(opened(), before + 1);
    assert_eq!(active_id(&screen), id);
}

#[test]
fn a_tab_closed_or_taken_elsewhere_meanwhile_is_not_sent_back() {
    use std::sync::atomic::Ordering::Release;
    let elsewhere = "https://weather.example.net/";
    for closed in [true, false] {
        let (mut shell, engine, _, id, _) = held();
        engine.views_linger.store(true, Release);
        answer(&mut shell, id, PageRequestDecision::Allow);
        let before = engine.calls().len();
        engine.views_linger.store(false, Release);
        if closed {
            shell.operation_close(id);
        } else {
            let effects = shell.items.navigate(id, elsewhere);
            shell.apply(effects);
        }
        shell.handle(Command::ViewCapacityRetry(id));
        let calls = engine.calls().split_off(before);
        assert!(
            !calls.iter().any(|call| call.contains(STORY)),
            "closed {closed}: {calls:?}"
        );
    }
}

#[test]
fn leaving_a_tab_that_showed_nothing_else_closes_it() {
    let (mut shell, engine, screen) = setup();
    shell.handle(Command::Bootstrap);
    let first = active_id(&screen);
    navigate_and_commit(&mut shell, first, STORY);
    shell.handle(Command::Open);
    let id = active_id(&screen);
    navigate_and_commit(&mut shell, id, SCAM);
    present_committed(&mut shell, id, SCAM);
    holding(&mut shell, id, true);
    answer(&mut shell, id, PageRequestDecision::Allow);
    assert!(engine.calls().contains(&format!("close {id}")));
    assert!(shell.items.tab(id).is_none());
    assert_eq!(active_id(&screen), first);
}

#[test]
fn a_held_page_never_has_the_screen_until_the_person_stays() {
    let (mut shell, engine, screen, id, _) = held();
    let fills = |shell: &mut Shell| {
        shell.handle(Command::Engine(EngineEvent::FullscreenChanged {
            id,
            active: true,
        }));
        shell.content_fullscreen() == Some(id)
    };
    let exits = || engine.fullscreen_exits.lock().unwrap().len();

    assert!(!fills(&mut shell));
    assert_eq!(exits(), 1);
    // And again at the next click.
    assert!(!fills(&mut shell));
    assert_eq!(exits(), 2);
    assert_eq!(request(&screen, id), card());

    answer(&mut shell, id, PageRequestDecision::Dismiss);
    holding(&mut shell, id, false);
    assert!(fills(&mut shell));
    assert_eq!(exits(), 2);
}

#[test]
fn a_page_that_has_the_screen_loses_it_once_it_holds() {
    let (mut shell, engine, _, id, _) = held();
    holding(&mut shell, id, false);
    shell.handle(Command::Engine(EngineEvent::FullscreenChanged {
        id,
        active: true,
    }));
    assert_eq!(shell.content_fullscreen(), Some(id));
    holding(&mut shell, id, true);
    assert_eq!(shell.content_fullscreen(), None);
    assert_eq!(*engine.fullscreen_exits.lock().unwrap(), vec![id]);
}

#[test]
fn staying_leaves_the_page_alone_and_keeps_nothing() {
    let (mut shell, engine, screen, id, store) = held();
    answer(&mut shell, id, PageRequestDecision::Dismiss);
    assert_eq!(request(&screen, id), None);
    assert!(engine.calls().contains(&format!("leave-alone {id}")));
    assert_eq!(
        store.app_setting(aven_core::scam_guard::TRUSTED_SETTING),
        None
    );
}

#[test]
fn trusting_the_site_is_kept_and_told_to_the_engine() {
    let (mut shell, engine, screen, id, store) = held();
    answer(&mut shell, id, PageRequestDecision::AlwaysAllow);
    assert_eq!(request(&screen, id), None);
    assert!(engine.calls().contains(&format!("leave-alone {id}")));
    assert_eq!(
        store
            .app_setting(aven_core::scam_guard::TRUSTED_SETTING)
            .as_deref(),
        Some("alert.example.com")
    );
    assert_eq!(
        engine.page_preferences("scam-trust").last().cloned(),
        Some("scam-trust alert.example.com".into())
    );
}

#[test]
fn a_site_seen_in_a_private_window_is_never_offered_nor_kept() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, _engine, screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    shell.handle(Command::Run("window.newPrivate".into()));
    let id = active_id(&screen);
    navigate_and_commit(&mut shell, id, SCAM);
    present_committed(&mut shell, id, SCAM);
    holding(&mut shell, id, true);
    let shown = Some(PageRequestView::Holding { site: None });
    assert_eq!(request(&screen, id), shown);
    answer(&mut shell, id, PageRequestDecision::AlwaysAllow);
    assert_eq!(
        store.app_setting(aven_core::scam_guard::TRUSTED_SETTING),
        None
    );
    assert_eq!(request(&screen, id), shown, "the card stays to be answered");
}

#[test]
fn a_page_cannot_push_away_the_card_that_names_it() {
    let (mut shell, engine, screen, id, _) = held();
    // By changing its own address, asking for a new tab or for a sign-in.
    commit_url(&mut shell, id, "https://alert.example.com/screen#2");
    assert_eq!(request(&screen, id), card());
    shell.handle(Command::Engine(EngineEvent::PageOpenBlocked {
        id,
        url: Some("https://ads.example.com/".into()),
    }));
    assert_eq!(request(&screen, id), card());
    shell.handle(Command::Engine(EngineEvent::HttpAuthRequested {
        id,
        prompt: HttpAuthPrompt {
            request: 4,
            host: "alert.example.com".into(),
            insecure: false,
            proxy: false,
            retry: false,
        },
    }));
    assert_eq!(request(&screen, id), card());
    assert!(engine.calls().contains(&format!("http-auth {id} 4 cancel")));
    // The engine alone says that the page is gone.
    commit_url(&mut shell, id, STORY);
    holding(&mut shell, id, false);
    assert_eq!(request(&screen, id), None);
}

#[test]
fn a_card_goes_with_the_view_it_was_about() {
    let (mut shell, _engine, screen, id, _) = held();
    shell.handle(Command::Engine(EngineEvent::Crashed { id }));
    assert_eq!(request(&screen, id), None);
    // A report that comes late, for a tab without a page, shows nothing.
    let _ = shell.items.hibernate(id);
    holding(&mut shell, id, true);
    assert_eq!(request(&screen, id), None);
}

#[test]
fn the_choice_and_the_trusted_sites_reach_the_engine_before_any_page() {
    let told = |engine: &FakeEngine| engine.page_preferences("scam-");
    let store = Arc::new(FakeStore::default());
    let (mut shell, engine, screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    assert_eq!(told(&engine), ["scam-trust ", "scam-guard true"]);
    for _ in 0..2 {
        shell.handle(Command::SetAppSetting {
            key: aven_core::scam_guard::SETTING.into(),
            value: "false".into(),
        });
    }
    // What is not a list of sites changes nothing.
    for value in ["www.work.example", "https://work.example/x"] {
        shell.handle(Command::SetAppSetting {
            key: aven_core::scam_guard::TRUSTED_SETTING.into(),
            value: value.into(),
        });
    }
    assert_eq!(
        told(&engine)[2..],
        ["scam-guard false", "scam-trust work.example"]
    );
    // Turned off, a report still on its way shows nothing.
    let id = active_id(&screen);
    navigate_and_commit(&mut shell, id, SCAM);
    holding(&mut shell, id, true);
    assert_eq!(request(&screen, id), None);

    let (mut again, engine2, _screen2) = setup_with(store);
    again.handle(Command::Bootstrap);
    assert_eq!(
        told(&engine2),
        ["scam-trust work.example", "scam-guard false"]
    );
}
