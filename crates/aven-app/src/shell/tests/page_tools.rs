use super::*;
use crate::PageShot;
use aven_core::reader_mode::{Action, Look, State};
use aven_core::screenshot::{Area, Picture, Refusal};

fn browsing(address: &str) -> (Shell, Arc<FakeEngine>, Screen, ItemId) {
    let (mut shell, engine, screen) = setup();
    shell.handle(Command::Bootstrap);
    let id = active_id(&screen);
    navigate_and_commit(&mut shell, id, address);
    (shell, engine, screen, id)
}

fn picture() -> Picture {
    Picture {
        png: vec![1, 2, 3],
        width: 936,
        height: 784,
        cut: false,
    }
}

fn shoot(shell: &mut Shell, area: Area) -> Result<PageShot, Refusal> {
    let (reply, answer) = std::sync::mpsc::sync_channel(1);
    shell.handle(Command::TakeScreenshot { area, reply });
    answer.recv().expect("an answer")
}

fn read(shell: &mut Shell, action: Action) -> State {
    let (reply, answer) = std::sync::mpsc::sync_channel(1);
    shell.handle(Command::ReaderMode {
        action,
        close: "Close".into(),
        reply,
    });
    answer.recv().expect("an answer")
}

#[test]
fn a_picture_comes_with_the_pages_place_and_its_site_alone() {
    let (mut shell, engine, _screen, id) = browsing("https://www.example.com/a?token=secret");
    engine.answer_screenshot(Ok(picture()));
    let shot = shoot(&mut shell, Area::Visible).expect("a picture");
    assert_eq!(shot.picture, picture());
    assert_eq!(shot.site, "example.com");
    assert!(!shot.private);
    let region = engine.layout_regions.lock().unwrap().last().copied();
    assert_eq!(Some(shot.place), region.flatten());
    assert!(shot.at.year >= 2026 && (1..=12).contains(&shot.at.month));
    assert!(!format!("{shot:?}").contains("secret"));

    shoot(&mut shell, Area::Whole).expect("a picture");
    assert_eq!(
        engine.screenshot_calls(),
        [(id, Area::Visible), (id, Area::Whole)]
    );
}

#[test]
fn the_place_of_a_page_in_a_split_is_its_own_pane() {
    let (mut shell, engine, screen, first) = browsing("https://one.example/");
    shell.handle(Command::Open);
    let second = active_id(&screen);
    navigate_and_commit(&mut shell, second, "https://two.example/");
    shell.handle(Command::SplitWith {
        other: first,
        axis: Axis::Row,
    });
    engine.answer_screenshot(Ok(picture()));
    let front = shoot(&mut shell, Area::Visible).expect("a picture").place;
    shell.handle(Command::Activate(first));
    let other = shoot(&mut shell, Area::Visible).expect("a picture").place;
    assert_eq!((front.y, front.height), (other.y, other.height));
    assert!(front.width < 936.0 && other.width < 936.0);
    assert!(front.x + front.width <= other.x || other.x + other.width <= front.x);
}

#[test]
fn a_private_windows_picture_says_so() {
    let (mut shell, engine, screen, _) = browsing("https://example.com/");
    shell.handle(Command::Run("window.newPrivate".into()));
    let private = active_id(&screen);
    navigate_and_commit(&mut shell, private, "https://private.example/");
    engine.answer_screenshot(Ok(picture()));
    let shot = shoot(&mut shell, Area::Visible).expect("a picture");
    assert!(shot.private);
    assert_eq!(shot.site, "private.example");
}

#[test]
fn without_a_page_in_front_there_is_no_picture_and_no_article() {
    let (mut shell, engine, _screen) = setup();
    shell.handle(Command::Bootstrap);
    // A new tab is Aven's own.
    assert_eq!(
        shoot(&mut shell, Area::Visible).unwrap_err(),
        Refusal::NoPage
    );
    assert_eq!(read(&mut shell, Action::Toggle), State::Unavailable);

    let (mut shell, other, _screen, _) = browsing("https://example.com/");
    shell.handle(Command::ShowBrowserPage(Some(crate::BrowserPage::Settings)));
    assert_eq!(shoot(&mut shell, Area::Whole).unwrap_err(), Refusal::NoPage);
    assert_eq!(read(&mut shell, Action::State), State::Unavailable);
    for engine in [engine, other] {
        assert!(engine.screenshot_calls().is_empty());
        assert!(engine.reader_calls().is_empty());
    }
}

#[test]
fn a_page_asleep_is_told_apart_from_no_page() {
    let (mut shell, engine, _screen, id) = browsing("https://example.com/");
    assert!(shell.items.mark_view_discarded(id));
    assert_eq!(
        shoot(&mut shell, Area::Visible).unwrap_err(),
        Refusal::Asleep
    );
    assert_eq!(read(&mut shell, Action::Toggle), State::Unavailable);
    assert!(engine.screenshot_calls().is_empty());
}

#[test]
fn a_page_in_full_screen_is_not_pictured_under_its_own_controls() {
    let (mut shell, engine, _screen, id) = browsing("https://video.example/");
    shell.handle(Command::SetWindowFocused(true));
    shell.handle(Command::Engine(EngineEvent::FullscreenChanged {
        id,
        active: true,
    }));
    assert_eq!(
        shoot(&mut shell, Area::Visible).unwrap_err(),
        Refusal::FullScreen
    );
    assert!(engine.screenshot_calls().is_empty());
}

#[test]
fn why_the_engine_took_no_picture_is_passed_on() {
    let (mut shell, engine, _screen, _) = browsing("https://example.com/");
    for refusal in [
        Refusal::Hidden,
        Refusal::Moved,
        Refusal::TooLarge,
        Refusal::Failed,
    ] {
        engine.answer_screenshot(Err(refusal));
        assert_eq!(shoot(&mut shell, Area::Whole).unwrap_err(), refusal);
    }
}

#[test]
fn the_reader_opens_in_the_look_chosen_and_follows_it() {
    let (mut shell, engine, _screen, id) = browsing("https://news.example/story");
    for (key, value) in [
        ("reader.text-size", "24"),
        ("reader.width", "wide"),
        ("reader.theme", "sepia"),
    ] {
        shell.handle(Command::SetAppSetting {
            key: key.into(),
            value: value.into(),
        });
    }
    let look = Look {
        text_size: 24,
        width: 86,
        theme: "sepia",
    };
    assert_eq!(engine.reader_looks().last(), Some(&look));
    assert_eq!(engine.reader_looks().len(), 3);
    assert_eq!(read(&mut shell, Action::Toggle), State::Open);
    assert_eq!(
        engine.reader_calls(),
        [(id, Action::Toggle, look, "Close".to_owned())]
    );
    // A value that is not offered is not stored, and reaches no page.
    shell.handle(Command::SetAppSetting {
        key: "reader.theme".into(),
        value: "neon".into(),
    });
    assert_eq!(engine.reader_looks().len(), 3);
}
