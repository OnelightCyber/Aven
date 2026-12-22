//! Pages shown in the person's language by the model they connected.
//!
//! Nothing is translated on its own. The person asks for one page, and says
//! yes once to the provider its text goes to. What is near the screen is
//! sent in small lots as the page is read, never a private window's page,
//! and what comes back only takes the place of the texts that were sent.
//! The yes is for the page it was asked about: once the tab has moved to
//! another site, the page there hands out nothing.
//! Nothing here is logged or kept.

use aven_ipc::page_assist::PageAssistFaultV1;
use serde::{Deserialize, Serialize};
use tauri::WebviewWindow;

use crate::{authorize, CallerPolicy};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PageTranslationStateV1 {
    /// The person has not agreed to this provider yet: nothing was sent.
    Ask,
    /// Asked for, with nothing to show yet.
    Working,
    /// The page is in the person's language as far as it was read.
    Shown,
    /// As shown, and the page has had its share: the rest stays as it was.
    Full,
    /// It ended early. What was translated stays.
    Failed,
}

/// A tab's translation as the interface shows it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, specta::Type)]
pub(crate) struct PageTranslationV1 {
    tab: String,
    state: PageTranslationStateV1,
    /// Who the text goes to, and the model there.
    provider: String,
    model: String,
    fault: Option<PageAssistFaultV1>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, specta::Type)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PageTranslateActionV1 {
    /// Translates the page, or gives it its own words back.
    Toggle,
    /// Agrees to the provider that was named, and translates.
    Agree,
    /// Takes a question or a failure away.
    Dismiss,
}

/// The translations standing now, for an interface that came up after.
#[tauri::command]
#[specta::specta]
pub(crate) fn page_translations(caller: WebviewWindow) -> Vec<PageTranslationV1> {
    if !authorize(&caller, CallerPolicy::Main, "page_translations") {
        return Vec::new();
    }
    #[cfg(feature = "work-product")]
    {
        product::views()
    }
    #[cfg(not(feature = "work-product"))]
    {
        Vec::new()
    }
}

/// What the person wants of the page `tab` shows. False when there was
/// nothing to do it to; what comes of it is told as it happens.
#[tauri::command]
#[specta::specta]
pub(crate) async fn page_translate(
    caller: WebviewWindow,
    tab: String,
    action: PageTranslateActionV1,
) -> bool {
    if !authorize(&caller, CallerPolicy::Main, "page_translate") {
        return false;
    }
    let Some(tab) = aven_core::ids::ItemId::parse(&tab) else {
        return false;
    };
    #[cfg(feature = "work-product")]
    {
        use tauri::Manager as _;
        product::act(caller.app_handle(), tab, action).await
    }
    #[cfg(not(feature = "work-product"))]
    {
        let _ = (tab, action);
        false
    }
}

/// The tab `tab` shows another address: a question or a failure about the
/// page before goes with it.
#[cfg(feature = "work-product")]
pub(crate) fn moved(tab: &str) {
    product::leave(tab, false);
}

/// The tab `tab` was closed.
#[cfg(feature = "work-product")]
pub(crate) fn closed(tab: &str) {
    product::leave(tab, true);
}

#[cfg(feature = "work-product")]
mod product {
    use std::collections::HashMap;
    use std::future::Future;
    use std::pin::Pin;
    use std::sync::{Arc, Mutex, OnceLock};
    use std::time::Duration;

    use aven_core::ids::ItemId;
    use aven_core::preferences::TRANSLATE_WITH;
    use aven_engine::page_translate::{lot_of, PageLot, PageTranslateCall};
    use aven_ipc::page_assist::WorkModelFaultV1;
    use aven_work_composition::page_assist::Translator;
    use tauri::Manager as _;
    use tokio::sync::oneshot;
    use tokio::task::JoinSet;

    use super::*;

    /// Lots with the model at once.
    const AT_ONCE: usize = 3;
    /// How long a lot that could not be translated waits to be sent again,
    /// and the longest a provider can ask for.
    const AGAIN_AFTER: Duration = Duration::from_millis(if cfg!(test) { 20 } else { 2_000 });
    const LONGEST_WAIT_MS: u32 = 30_000;
    const MAX_TABS: usize = 64;

    struct Run {
        /// Names this translation: what an older one still says is not heard.
        token: u64,
        view: PageTranslationV1,
        /// Waits for the person to agree, with the site they were asked
        /// about.
        translator: Option<(Translator, String)>,
        /// Dropped to end the work under way.
        stop: Option<oneshot::Sender<()>>,
    }

    #[derive(Default)]
    struct State {
        last: u64,
        runs: HashMap<ItemId, Run>,
    }

    impl State {
        /// A new translation of `tab`, in place of any other.
        fn begin(&mut self, tab: ItemId) -> Option<u64> {
            if self.runs.len() >= MAX_TABS && !self.runs.contains_key(&tab) {
                return None;
            }
            self.last += 1;
            self.runs.insert(
                tab,
                Run {
                    token: self.last,
                    view: PageTranslationV1 {
                        tab: tab.to_string(),
                        state: PageTranslationStateV1::Working,
                        provider: String::new(),
                        model: String::new(),
                        fault: None,
                    },
                    translator: None,
                    stop: None,
                },
            );
            Some(self.last)
        }

        fn run(&mut self, tab: ItemId, token: u64) -> Option<&mut Run> {
            self.runs.get_mut(&tab).filter(|run| run.token == token)
        }

        /// Where the translation stands now; false when it already did, or
        /// is no longer the tab's.
        fn stands(&mut self, tab: ItemId, token: u64, state: PageTranslationStateV1) -> bool {
            self.run(tab, token)
                .filter(|run| run.view.state != state)
                .map(|run| run.view.state = state)
                .is_some()
        }

        fn fails(&mut self, tab: ItemId, token: u64, fault: PageAssistFaultV1) -> bool {
            let failed = self.stands(tab, token, PageTranslationStateV1::Failed);
            if let Some(run) = self.run(tab, token).filter(|_| failed) {
                run.view.fault = Some(fault);
            }
            failed
        }

        /// Drops what is only said about the page the tab showed, or all of
        /// it once the tab is closed. Work under way ends by itself: the
        /// page that did it is gone.
        fn leaves(&mut self, tab: ItemId, closed: bool) -> bool {
            let waits = self.runs.get(&tab).is_some_and(|run| {
                closed
                    || matches!(
                        run.view.state,
                        PageTranslationStateV1::Ask | PageTranslationStateV1::Failed
                    )
            });
            waits && self.runs.remove(&tab).is_some()
        }

        fn ends(&mut self, tab: ItemId, token: u64) -> bool {
            self.run(tab, token).is_some() && self.runs.remove(&tab).is_some()
        }

        fn views(&self) -> Vec<PageTranslationV1> {
            let mut runs: Vec<&Run> = self.runs.values().collect();
            runs.sort_by_key(|run| run.token);
            runs.into_iter().map(|run| run.view.clone()).collect()
        }
    }

    static STATE: Mutex<Option<State>> = Mutex::new(None);
    /// Set by the first translation: before it there is nothing to tell.
    static APP: OnceLock<tauri::AppHandle> = OnceLock::new();

    fn with_state<T>(apply: impl FnOnce(&mut State) -> T) -> T {
        let mut state = STATE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        apply(state.get_or_insert_with(State::default))
    }

    pub(super) fn views() -> Vec<PageTranslationV1> {
        with_state(|state| state.views())
    }

    pub(super) fn leave(tab: &str, closed: bool) {
        let (Some(app), Some(tab)) = (APP.get(), ItemId::parse(tab)) else {
            return;
        };
        if with_state(|state| state.leaves(tab, closed)) {
            announce(app);
        }
    }

    /// Tells the interface where translations stand: data written as JSON,
    /// never as code.
    fn announce(app: &tauri::AppHandle) {
        let Ok(views) = serde_json::to_string(&views()) else {
            return;
        };
        if let Some(window) = app.get_webview_window(crate::MAIN_LABEL) {
            let _ = window.eval(format!(
                "window.dispatchEvent(new CustomEvent('aven:page-translations',{{detail:{views}}}))"
            ));
        }
    }

    /// One step in the page. None once it moved on.
    async fn ask(tab: ItemId, call: PageTranslateCall) -> Option<serde_json::Value> {
        let engine = crate::page_assist::engine()?;
        let (sender, receiver) = oneshot::channel();
        engine.page_translate(tab, call, move |answer| {
            let _ = sender.send(answer);
        });
        receiver.await.ok()?
    }

    pub(super) async fn act(
        app: &tauri::AppHandle,
        tab: ItemId,
        action: PageTranslateActionV1,
    ) -> bool {
        let _ = APP.set(app.clone());
        match action {
            PageTranslateActionV1::Dismiss => {
                let left = with_state(|state| state.leaves(tab, false));
                if left {
                    announce(app);
                }
                left
            }
            PageTranslateActionV1::Agree => {
                let agreed = with_state(|state| {
                    let run = state.runs.get_mut(&tab)?;
                    Some((run.token, run.translator.take()?))
                });
                let Some((token, (translator, origin))) = agreed else {
                    return false;
                };
                if let Some(shell) = app.try_state::<aven_app::Handle>() {
                    let _ = shell.dispatch(aven_app::Command::SetAppSetting {
                        key: TRANSLATE_WITH.to_owned(),
                        value: translator.provider().to_owned(),
                    });
                }
                start(app, tab, token, translator, origin);
                true
            }
            PageTranslateActionV1::Toggle => toggle(app, tab).await,
        }
    }

    async fn toggle(app: &tauri::AppHandle, tab: ItemId) -> bool {
        let last = with_state(|state| {
            if let Some(run) = state.runs.get(&tab) {
                if run.view.state == PageTranslationStateV1::Ask {
                    return Some(PageTranslationStateV1::Ask);
                }
            }
            state.runs.remove(&tab).map(|run| run.view.state)
        });
        match last {
            // Already asked: the question stands.
            Some(PageTranslationStateV1::Ask) => return true,
            // Beginning again puts the page's own words back first.
            Some(PageTranslationStateV1::Failed) | None => {}
            Some(_) => {
                announce(app);
                let _ = ask(tab, PageTranslateCall::Stop).await;
                return true;
            }
        }
        let Some(token) = with_state(|state| state.begin(tab)) else {
            return false;
        };
        announce(app);
        let translator =
            crate::page_assist::translator(&tab.to_string(), crate::menu_text::language()).await;
        let (translator, origin) = match translator {
            Ok(translator) => translator,
            Err(fault) => {
                if with_state(|state| state.fails(tab, token, fault)) {
                    announce(app);
                }
                return true;
            }
        };
        let agreed = crate::app_setting(TRANSLATE_WITH);
        let known = with_state(|state| {
            let run = state.run(tab, token)?;
            run.view.provider = translator.provider().to_owned();
            run.view.model = translator.model().to_owned();
            if agreed.as_deref() == Some(translator.provider()) {
                return Some(Some((translator, origin)));
            }
            run.view.state = PageTranslationStateV1::Ask;
            run.translator = Some((translator, origin));
            Some(None)
        });
        match known {
            Some(Some((translator, origin))) => start(app, tab, token, translator, origin),
            Some(None) => announce(app),
            None => {}
        }
        true
    }

    fn start(
        app: &tauri::AppHandle,
        tab: ItemId,
        token: u64,
        translator: Translator,
        origin: String,
    ) {
        let (stop, mut stopped) = oneshot::channel();
        let standing = with_state(|state| {
            state.run(tab, token).map(|run| {
                run.stop = Some(stop);
                run.view.state = PageTranslationStateV1::Working;
            })
        });
        if standing.is_none() {
            return;
        }
        announce(app);
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let shown = {
                let app = app.clone();
                move || {
                    let now = PageTranslationStateV1::Shown;
                    if with_state(|state| state.stands(tab, token, now)) {
                        announce(&app);
                    }
                }
            };
            let page = move |call| -> Answer { Box::pin(ask(tab, call)) };
            let translator = Arc::new(translator);
            let model = move |texts: Vec<String>| -> Answers {
                let translator = translator.clone();
                Box::pin(async move { translator.translate(&texts).await })
            };
            let end = tokio::select! {
                biased;
                _ = &mut stopped => return,
                end = work(token, origin, page, model, shown) => end,
            };
            let full = end == End::Full;
            let told = with_state(|state| match end {
                End::Gone => state.ends(tab, token),
                End::Full => state.stands(tab, token, PageTranslationStateV1::Full),
                End::Failed(fault) => state.fails(tab, token, fault),
            });
            if told {
                announce(&app);
            }
            if !full {
                return;
            }
            // A page that had its share answers this only by going away.
            tokio::select! {
                biased;
                _ = stopped => return,
                _ = ask(tab, PageTranslateCall::Next { token }) => {}
            }
            if with_state(|state| state.ends(tab, token)) {
                announce(&app);
            }
        });
    }

    #[derive(Debug, Eq, PartialEq)]
    enum End {
        /// The page moved on.
        Gone,
        /// The page has had its share.
        Full,
        Failed(PageAssistFaultV1),
    }

    type Answer = Pin<Box<dyn Future<Output = Option<serde_json::Value>> + Send>>;
    type Answers =
        Pin<Box<dyn Future<Output = Result<Vec<Option<String>>, PageAssistFaultV1>> + Send>>;

    /// Translates a page from its first texts to its last: lots are taken as
    /// the page is read, a few are with the model at once, and each is shown
    /// as it comes back.
    async fn work(
        token: u64,
        origin: String,
        page: impl Fn(PageTranslateCall) -> Answer + Clone + Send + 'static,
        model: impl Fn(Vec<String>) -> Answers + Clone + Send + 'static,
        shown: impl Fn(),
    ) -> End {
        match page(PageTranslateCall::Start { token, origin }).await {
            None => return End::Gone,
            Some(found) if found.as_u64().unwrap_or(0) == 0 => {
                return End::Failed(PageAssistFaultV1::Unreadable)
            }
            Some(_) => {}
        }
        let mut lots = JoinSet::new();
        let mut any = false;
        let mut over = false;
        let mut next = page(PageTranslateCall::Next { token });
        loop {
            if over && lots.is_empty() {
                return End::Full;
            }
            tokio::select! {
                Some(done) = lots.join_next(), if !lots.is_empty() => match done {
                    Ok(Ok(true)) => {
                        any = true;
                        shown();
                    }
                    // A lot without one usable answer is left as it was,
                    // unless nothing was ever answered.
                    Ok(Ok(false)) if any => {}
                    Ok(Ok(false)) => return End::Failed(PageAssistFaultV1::NoAnswer),
                    Ok(Err(fault)) => return End::Failed(fault),
                    Err(_) => return End::Failed(PageAssistFaultV1::Unavailable),
                },
                answer = &mut next, if !over && lots.len() < AT_ONCE => {
                    match lot_of(answer) {
                        None => return End::Gone,
                        Some(PageLot::Full) => over = true,
                        Some(PageLot::Texts { lot, texts }) => {
                            lots.spawn(one(token, lot, texts, page.clone(), model.clone()));
                            next = page(PageTranslateCall::Next { token });
                        }
                    }
                }
            }
        }
    }

    /// One lot there and back. Whether anything of it was answered.
    async fn one(
        token: u64,
        lot: u64,
        texts: Vec<String>,
        page: impl Fn(PageTranslateCall) -> Answer,
        model: impl Fn(Vec<String>) -> Answers,
    ) -> Result<bool, PageAssistFaultV1> {
        let answers = match model(texts.clone()).await {
            Err(fault) => {
                tokio::time::sleep(again_after(&fault).ok_or(fault)?).await;
                model(texts).await?
            }
            Ok(answers) => answers,
        };
        let any = answers.iter().any(Option::is_some);
        let _ = page(PageTranslateCall::Put {
            token,
            lot,
            texts: answers,
        })
        .await;
        Ok(any)
    }

    /// How long until a lot may be sent once more; none for a failure that
    /// only the person can do something about.
    fn again_after(fault: &PageAssistFaultV1) -> Option<Duration> {
        match fault {
            PageAssistFaultV1::Model {
                fault:
                    WorkModelFaultV1::RateLimited
                    | WorkModelFaultV1::ProviderDown
                    | WorkModelFaultV1::Unreachable,
                retry_after_ms,
            } => match retry_after_ms {
                Some(ms) if *ms > LONGEST_WAIT_MS => None,
                Some(ms) => Some(Duration::from_millis(u64::from(*ms)).max(AGAIN_AFTER)),
                None => Some(AGAIN_AFTER),
            },
            _ => None,
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use serde_json::json;
        use std::collections::VecDeque;

        const SITE: &str = "https://site.example";

        /// A lot's number and what its texts became.
        type Shown = (u64, Vec<Option<String>>);

        /// A page that hands out `lots`, then waits for ever or ends.
        #[derive(Clone)]
        struct Page {
            lots: Arc<Mutex<VecDeque<serde_json::Value>>>,
            put: Arc<Mutex<Vec<Shown>>>,
            texts: u64,
        }

        fn page(texts: u64, lots: Vec<serde_json::Value>) -> Page {
            Page {
                lots: Arc::new(Mutex::new(lots.into())),
                put: Arc::default(),
                texts,
            }
        }

        impl Page {
            fn answers(&self) -> impl Fn(PageTranslateCall) -> Answer + Clone + Send + 'static {
                let page = self.clone();
                move |call| {
                    let answer = match call {
                        PageTranslateCall::Start { origin, .. } => {
                            (origin == SITE).then(|| json!(page.texts))
                        }
                        PageTranslateCall::Next { .. } => {
                            // A null stands for a page that moved on.
                            let next = page.lots.lock().unwrap().pop_front();
                            match next {
                                Some(next) => Some(next).filter(|next| !next.is_null()),
                                None => return Box::pin(std::future::pending()),
                            }
                        }
                        PageTranslateCall::Put { lot, texts, .. } => {
                            page.put.lock().unwrap().push((lot, texts));
                            Some(json!(true))
                        }
                        PageTranslateCall::Stop => None,
                    };
                    Box::pin(std::future::ready(answer))
                }
            }
        }

        fn upper(texts: Vec<String>) -> Answers {
            Box::pin(async move { Ok(texts.iter().map(|t| Some(t.to_uppercase())).collect()) })
        }
        fn full() -> serde_json::Value {
            json!({"id": 0, "texts": []})
        }
        fn failing(fault: WorkModelFaultV1) -> PageAssistFaultV1 {
            PageAssistFaultV1::Model {
                fault,
                retry_after_ms: None,
            }
        }

        #[tokio::test]
        async fn each_lot_comes_back_under_its_own_number_until_the_page_is_done() {
            let page = page(
                5,
                (1..=5)
                    .map(|id| json!({"id": id, "texts": [format!("text {id}")]}))
                    .chain([full()])
                    .collect(),
            );
            let told = Mutex::new(0);
            let end = work(9, SITE.into(), page.answers(), upper, || {
                *told.lock().unwrap() += 1
            })
            .await;
            assert_eq!(end, End::Full);
            let mut put = page.put.lock().unwrap().clone();
            put.sort();
            assert_eq!(put.len(), 5);
            for (lot, texts) in put {
                assert_eq!(texts, [Some(format!("TEXT {lot}"))]);
            }
            assert_eq!(*told.lock().unwrap(), 5);
        }

        #[tokio::test]
        async fn a_page_that_moves_on_or_has_no_text_ends_it() {
            let gone = page(1, vec![serde_json::Value::Null]);
            assert_eq!(
                work(1, SITE.into(), gone.answers(), upper, || {}).await,
                End::Gone
            );
            let empty = page(0, Vec::new());
            assert_eq!(
                work(1, SITE.into(), empty.answers(), upper, || {}).await,
                End::Failed(PageAssistFaultV1::Unreadable)
            );
            // What is not a lot is not sent.
            let odd = page(1, vec![json!({"id": 1, "texts": [7]})]);
            assert_eq!(
                work(1, SITE.into(), odd.answers(), upper, || {}).await,
                End::Gone
            );
        }

        #[tokio::test]
        async fn a_passing_failure_is_tried_once_more_and_another_ends_it() {
            let lots = || vec![json!({"id": 1, "texts": ["a"]}), full()];
            let calls = Arc::new(Mutex::new(0));
            let counted = |fails: usize, fault: PageAssistFaultV1| {
                let calls = calls.clone();
                *calls.lock().unwrap() = 0;
                move |texts: Vec<String>| -> Answers {
                    *calls.lock().unwrap() += 1;
                    if *calls.lock().unwrap() > fails {
                        return upper(texts);
                    }
                    Box::pin(async move { Err(fault) })
                }
            };
            let busy = failing(WorkModelFaultV1::RateLimited);
            let first = page(1, lots());
            let end = work(1, SITE.into(), first.answers(), counted(1, busy), || {}).await;
            assert_eq!((end, *calls.lock().unwrap()), (End::Full, 2));
            let second = page(1, lots());
            let end = work(1, SITE.into(), second.answers(), counted(2, busy), || {}).await;
            assert_eq!((end, *calls.lock().unwrap()), (End::Failed(busy), 2));
            assert!(second.put.lock().unwrap().is_empty());
            // A key that is refused is not tried again.
            let refused = failing(WorkModelFaultV1::KeyRefused);
            let third = page(1, lots());
            let end = work(1, SITE.into(), third.answers(), counted(9, refused), || {}).await;
            assert_eq!((end, *calls.lock().unwrap()), (End::Failed(refused), 1));
        }

        #[tokio::test]
        async fn a_model_that_answers_nothing_usable_is_said_so() {
            let nothing = |texts: Vec<String>| -> Answers {
                Box::pin(async move { Ok(vec![None; texts.len()]) })
            };
            let silent = page(1, vec![json!({"id": 1, "texts": ["a"]})]);
            assert_eq!(
                work(1, SITE.into(), silent.answers(), nothing, || {}).await,
                End::Failed(PageAssistFaultV1::NoAnswer)
            );
        }

        #[tokio::test]
        async fn a_page_of_another_site_than_the_one_agreed_to_sends_nothing() {
            let bank = page(3, vec![json!({"id": 1, "texts": ["my balance"]})]);
            let asked = Arc::new(Mutex::new(0));
            let counted = {
                let asked = asked.clone();
                move |texts: Vec<String>| {
                    *asked.lock().unwrap() += 1;
                    upper(texts)
                }
            };
            let agreed = "https://news.example".to_owned();
            let end = work(1, agreed, bank.answers(), counted, || {}).await;
            assert_eq!((end, *asked.lock().unwrap()), (End::Gone, 0));
        }

        #[test]
        fn a_question_goes_with_its_page_and_all_of_it_with_its_tab() {
            for (standing, moves) in [
                (PageTranslationStateV1::Ask, true),
                (PageTranslationStateV1::Failed, true),
                (PageTranslationStateV1::Working, false),
                (PageTranslationStateV1::Shown, false),
                (PageTranslationStateV1::Full, false),
            ] {
                let mut state = State::default();
                let tab = ItemId::generate();
                let token = state.begin(tab).expect("begun");
                state.stands(tab, token, standing);
                assert!(!state.leaves(ItemId::generate(), true));
                assert_eq!(state.leaves(tab, false), moves, "{standing:?}");
                assert_eq!(state.leaves(tab, true), !moves, "{standing:?}");
                assert!(state.views().is_empty());
            }
        }

        #[test]
        fn an_older_translation_of_the_tab_is_not_heard() {
            let mut state = State::default();
            let tab = ItemId::generate();
            let old = state.begin(tab).expect("begun");
            let new = state.begin(tab).expect("begun");
            assert!(!state.stands(tab, old, PageTranslationStateV1::Shown));
            assert!(!state.fails(tab, old, PageAssistFaultV1::NoAnswer));
            assert!(!state.ends(tab, old));
            assert!(state.stands(tab, new, PageTranslationStateV1::Shown));
            assert!(!state.stands(tab, new, PageTranslationStateV1::Shown));
            assert!(state.fails(tab, new, PageAssistFaultV1::NoAnswer));
            assert_eq!(state.views()[0].fault, Some(PageAssistFaultV1::NoAnswer));
            assert!(state.ends(tab, new));
            assert!(state.views().is_empty());
        }

        #[test]
        fn translations_are_bounded_and_a_tab_keeps_its_own() {
            let mut state = State::default();
            let first = ItemId::generate();
            assert!(state.begin(first).is_some());
            for _ in 1..MAX_TABS {
                assert!(state.begin(ItemId::generate()).is_some());
            }
            assert!(state.begin(ItemId::generate()).is_none());
            assert!(state.begin(first).is_some());
        }

        #[test]
        fn only_a_failure_that_passes_is_waited_for() {
            assert_eq!(
                again_after(&failing(WorkModelFaultV1::Unreachable)),
                Some(AGAIN_AFTER)
            );
            let told = |ms| PageAssistFaultV1::Model {
                fault: WorkModelFaultV1::RateLimited,
                retry_after_ms: Some(ms),
            };
            assert_eq!(again_after(&told(9_000)), Some(Duration::from_secs(9)));
            assert_eq!(again_after(&told(LONGEST_WAIT_MS + 1)), None);
            assert_eq!(again_after(&failing(WorkModelFaultV1::MissingKey)), None);
            assert_eq!(again_after(&PageAssistFaultV1::AiOff), None);
        }
    }
}
