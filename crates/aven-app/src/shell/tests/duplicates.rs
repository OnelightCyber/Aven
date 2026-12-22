use super::*;
use aven_core::ports::engine::{CaptureDeviceState, MediaCaptureState, NavigationPresentationId};

type Told = Arc<Mutex<Vec<String>>>;

struct Tabs {
    shell: Shell,
    engine: Arc<FakeEngine>,
    told: Told,
}

impl Tabs {
    fn new() -> Self {
        let engine = Arc::new(FakeEngine::default());
        let told = Told::default();
        let sink = told.clone();
        let mut shell = Shell::new(
            engine.clone(),
            Arc::new(FakeStore::default()),
            Arc::new(FakeChrome),
            Box::new(move |projection| {
                if let Projection::UiCommand(command) = projection {
                    if let Some(result) = command.strip_prefix("tabs.duplicates=") {
                        sink.lock().unwrap().push(result.to_owned());
                    }
                }
            }),
        );
        shell.handle(Command::SetWindowSize(Size::new(1200.0, 800.0)));
        shell.handle(Command::Bootstrap);
        Self {
            shell,
            engine,
            told,
        }
    }

    fn front(&self) -> ItemId {
        self.shell.windows.focused().unwrap().active.unwrap()
    }

    fn open(&mut self, address: &str) -> ItemId {
        if self.shell.items.tab(self.front()).unwrap().url.is_some() {
            self.shell.handle(Command::Open);
        }
        let id = self.front();
        navigate_and_commit(&mut self.shell, id, address);
        id
    }

    fn sweep(&mut self) -> OperationDisposition {
        self.shell
            .handle_operation(Command::Run("tab.closeDuplicates".into()))
    }

    fn asked(&self, id: ItemId) -> Option<DiscardProbeId> {
        let prefix = format!("probe-discard {id} ");
        self.engine
            .calls()
            .iter()
            .rev()
            .find_map(|call| call.strip_prefix(&prefix)?.parse().ok())
            .map(DiscardProbeId)
    }

    fn answer(&mut self, id: ItemId, can_discard: bool) {
        let probe = self.asked(id).expect("the page was asked");
        self.shell
            .handle(Command::Engine(EngineEvent::DiscardSafety {
                id,
                probe,
                can_discard,
            }));
    }

    fn has(&self, id: ItemId) -> bool {
        self.shell.items.tab(id).is_some()
    }

    fn told(&self) -> Vec<String> {
        self.told.lock().unwrap().clone()
    }
}

#[test]
fn repeated_tabs_close_once_their_pages_agree_and_can_be_reopened() {
    let mut tabs = Tabs::new();
    let first = tabs.open("https://a.example/one");
    let second = tabs.open("https://a.example/one");
    let other = tabs.open("https://a.example/two");
    let front = tabs.open("https://a.example/one");
    let started = tabs.sweep();
    assert_eq!(started.outcome, OperationOutcome::Deferred);
    assert!(tabs.has(first) && tabs.has(second), "each is asked first");
    assert!(tabs.told().is_empty());
    // A second ask while the first is under way adds nothing to it.
    assert_eq!(tabs.sweep().outcome, OperationOutcome::NoOp);

    tabs.answer(first, true);
    tabs.answer(second, true);
    assert!(!tabs.has(first) && !tabs.has(second));
    assert!(tabs.has(other) && tabs.has(front));
    assert_eq!(tabs.front(), front);
    assert_eq!(tabs.told(), ["2/0"]);

    tabs.shell.handle(Command::Run("tab.reopen".into()));
    let back = tabs.front();
    let url = tabs.shell.items.tab(back).unwrap().url.clone().unwrap();
    assert_eq!(url.as_str(), "https://a.example/one");
}

#[test]
fn nothing_repeated_says_so_and_closes_nothing() {
    let mut tabs = Tabs::new();
    let a = tabs.open("https://a.example/");
    // Another part of a page, another scheme and a blank tab are not the same.
    let part = tabs.open("https://a.example/#part");
    let plain = tabs.open("http://a.example/");
    tabs.shell.handle(Command::Open);
    tabs.shell.handle(Command::Open);
    assert_eq!(tabs.sweep().outcome, OperationOutcome::NoOp);
    assert!([a, part, plain].into_iter().all(|id| tabs.has(id)));
    assert_eq!(tabs.told(), ["0/0"]);
}

#[test]
fn the_kept_one_is_the_tab_in_front_then_an_essential_then_the_last_used() {
    let mut tabs = Tabs::new();
    let essential = tabs.open("https://kept.example/");
    tabs.shell.handle(Command::SetTabEssential {
        id: essential,
        essential: true,
        before: None,
    });
    let loose = tabs.open("https://kept.example/");
    let old = tabs.open("https://used.example/");
    let used = tabs.open("https://used.example/");
    tabs.shell.handle(Command::Activate(loose));
    let front = tabs.open("https://front.example/");
    tabs.sweep();
    tabs.answer(loose, true);
    tabs.answer(old, true);
    assert!(!tabs.has(loose) && !tabs.has(old));
    assert!([essential, used, front].into_iter().all(|id| tabs.has(id)));

    // In front, the open one stays, and an Essential is never closed for it.
    let again = tabs.open("https://kept.example/");
    assert_eq!(tabs.sweep().outcome, OperationOutcome::NoOp);
    assert!(tabs.has(again) && tabs.has(essential));
}

#[test]
fn a_tab_in_use_is_never_closed_nor_even_asked() {
    let mut tabs = Tabs::new();
    let [heard, filmed, loading, asking] = [(); 4].map(|()| tabs.open("https://busy.example/"));
    tabs.open("https://busy.example/");
    tabs.shell
        .handle(Command::Engine(EngineEvent::AudioChanged {
            id: heard,
            audible: true,
        }));
    assert!(tabs.shell.items.set_media_capture(
        filmed,
        Some((
            NavigationPresentationId::from_raw(1),
            MediaCaptureState {
                camera: CaptureDeviceState::Active,
                microphone: CaptureDeviceState::None,
            },
        ))
    ));
    tabs.shell.items.set_loading(loading, true);
    tabs.shell
        .items
        .set_page_request(asking, aven_core::item::PageRequest::Popup { url: None });
    let before = tabs.engine.calls().len();
    assert_eq!(tabs.sweep().outcome, OperationOutcome::NoOp);
    assert!([heard, filmed, loading, asking]
        .into_iter()
        .all(|id| tabs.has(id)));
    assert!(!tabs.engine.calls()[before..]
        .iter()
        .any(|call| call.starts_with("probe-discard")));
    assert_eq!(tabs.told(), ["0/4"]);
}

#[test]
fn a_page_that_would_lose_something_or_says_nothing_stays() {
    let mut tabs = Tabs::new();
    let form = tabs.open("https://a.example/");
    let silent = tabs.open("https://a.example/");
    let plain = tabs.open("https://a.example/");
    let front = tabs.open("https://a.example/");
    tabs.sweep();
    tabs.answer(form, false);
    tabs.answer(plain, true);
    let probe = tabs.asked(silent).unwrap();
    // A late answer to some other question changes nothing.
    tabs.shell
        .handle(Command::Engine(EngineEvent::DiscardSafety {
            id: silent,
            probe: DiscardProbeId(probe.0 + 100),
            can_discard: true,
        }));
    assert!(tabs.has(silent) && tabs.told().is_empty());
    tabs.shell
        .handle(Command::DiscardProbeTimeout { id: silent, probe });
    assert!([form, silent, front].into_iter().all(|id| tabs.has(id)));
    assert!(!tabs.has(plain));
    assert_eq!(tabs.told(), ["1/2"]);
}

#[test]
fn a_tab_chosen_or_gone_elsewhere_while_its_page_was_asked_stays() {
    let mut tabs = Tabs::new();
    let chosen = tabs.open("https://a.example/");
    let moved = tabs.open("https://a.example/");
    let front = tabs.open("https://a.example/");
    tabs.sweep();
    tabs.shell.handle(Command::Activate(chosen));
    navigate_and_commit(&mut tabs.shell, moved, "https://b.example/");
    tabs.answer(chosen, true);
    tabs.answer(moved, true);
    assert!([chosen, moved, front].into_iter().all(|id| tabs.has(id)));
    assert_eq!(tabs.told(), ["0/2"]);
}

#[test]
fn a_sleeping_repeat_closes_at_once() {
    let mut tabs = Tabs::new();
    let asleep = tabs.open("https://a.example/");
    let front = tabs.open("https://a.example/");
    assert!(tabs.shell.items.mark_view_discarded(asleep));
    let done = tabs.sweep();
    assert_ne!(done.outcome, OperationOutcome::Rejected);
    assert!(!tabs.has(asleep) && tabs.has(front));
    assert_eq!(tabs.told(), ["1/0"]);
}
