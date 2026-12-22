//! Tells a tab's scam guard what WebView2 sees of its page, and carries out
//! what the guard decides: the page leaves full screen and each dialog it
//! opens is closed at once.
//!
//! Dialogs are seen and closed through the view's DevTools channel: WebView2
//! reports them to its host only when it is not the one showing them, and
//! takes a change of who shows them only for the next document. Nothing
//! is put in the page's own world: what the page says, and whether it took the
//! pointer, are read from a world of our own, and only once the guard asks.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use aven_core::scam_guard::{Dialog, ScamGuard, Verdict, MAX_TEXT};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2, ICoreWebView2Controller, ICoreWebView2DevToolsProtocolEventReceiver,
    COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN,
};
use webview2_com::{
    AcceleratorKeyPressedEventHandler, ContainsFullScreenElementChangedEventHandler,
    ContentLoadingEventHandler, DevToolsProtocolEventReceivedEventHandler,
    HistoryChangedEventHandler,
};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO, VK_ESCAPE};
use windows_core::{BOOL, HSTRING, PWSTR};
use wry::WebViewExtWindows;

use super::fullscreen::{contains_fullscreen_element, exit_core, in_own_world};

const WORLD: &str = "aven-scam-guard";
/// Answering a dialog is itself a key or a click, whose end comes a little
/// after the dialog is gone.
const ANSWERING: Duration = Duration::from_millis(150);

/// Settles once the page has the pointer, or has left full screen. It may not
/// be in it yet when this first runs.
const POINTER_TAKEN: &str = "new Promise((done) => { \
     const end = (taken) => { \
       document.removeEventListener('pointerlockchange', locked); \
       document.removeEventListener('fullscreenchange', left); \
       done(taken); }; \
     const locked = () => { if (document.pointerLockElement) end(true); }; \
     const left = () => { if (!document.fullscreenElement) end(false); }; \
     document.addEventListener('pointerlockchange', locked); \
     document.addEventListener('fullscreenchange', left); locked(); })";

fn page_text() -> String {
    format!(
        "(document.title + '\\n' + (document.body ? document.body.innerText : '')).slice(0, {MAX_TEXT})"
    )
}

struct Watch {
    core: ICoreWebView2,
    guard: RefCell<ScamGuard>,
    /// The dialog on screen, and when the last one closed.
    showing: Cell<Option<Dialog>>,
    closed: Cell<Option<Instant>>,
    /// Another document was committed since the history last changed.
    fresh: Cell<bool>,
    could_go_forward: Cell<bool>,
    /// Where in a flooded history the page was when last looked at.
    position: Cell<usize>,
    reading: Cell<bool>,
    /// Says whether the page holds the person.
    report: Box<dyn Fn(bool)>,
}

pub(crate) struct ScamWatch {
    watch: Rc<Watch>,
    controller: ICoreWebView2Controller,
    dialogs: Vec<(ICoreWebView2DevToolsProtocolEventReceiver, i64)>,
    screen: i64,
    keys: i64,
    loading: i64,
    history: i64,
}

impl Drop for ScamWatch {
    fn drop(&mut self) {
        if self.watch.guard.borrow().holds() {
            (self.watch.report)(false);
        }
        let core = &self.watch.core;
        // SAFETY: the exact registrations on the STA-owned core.
        unsafe {
            for (receiver, token) in &self.dialogs {
                let _ = receiver.remove_DevToolsProtocolEventReceived(*token);
            }
            let _ = core.remove_ContainsFullScreenElementChanged(self.screen);
            let _ = core.remove_ContentLoading(self.loading);
            let _ = core.remove_HistoryChanged(self.history);
            let _ = self.controller.remove_AcceleratorKeyPressed(self.keys);
        }
    }
}

impl ScamWatch {
    /// Watches `view`. `report` says that its page holds the person, and
    /// that it no longer does.
    pub(crate) fn install(
        view: &wry::WebView,
        report: impl Fn(bool) + 'static,
    ) -> windows_core::Result<Self> {
        let core = view.webview();
        let controller = view.controller();
        let watch = Rc::new(Watch {
            core: core.clone(),
            guard: RefCell::new(ScamGuard::default()),
            showing: Cell::new(None),
            closed: Cell::new(None),
            fresh: Cell::new(false),
            could_go_forward: Cell::new(false),
            position: Cell::new(0),
            reading: Cell::new(false),
            report: Box::new(report),
        });
        // Registered one by one into the owner, so that a refusal part of the
        // way takes back what was already in place.
        let mut installed = Self {
            watch: watch.clone(),
            controller: controller.clone(),
            dialogs: Vec::new(),
            screen: 0,
            keys: 0,
            loading: 0,
            history: 0,
        };
        installed.dialogs.push(
            watch.listen("Page.javascriptDialogOpening", |watch, parameters| {
                watch.dialog_opened(dialog_of(parameters))
            })?,
        );
        installed.dialogs.push(
            watch.listen("Page.javascriptDialogClosed", |watch, parameters| {
                watch.dialog_closed(accepted(parameters))
            })?,
        );

        let owner = Rc::downgrade(&watch);
        let screen = ContainsFullScreenElementChangedEventHandler::create(Box::new(move |_, _| {
            with(&owner, Watch::screen_changed);
            Ok(())
        }));
        let owner = Rc::downgrade(&watch);
        let keys = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else {
                return Ok(());
            };
            let mut kind = COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN;
            let mut key = 0_u32;
            // SAFETY: the arguments are live for this callback.
            unsafe {
                args.KeyEventKind(&mut kind)?;
                args.VirtualKey(&mut key)?;
            }
            if kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN && key == u32::from(VK_ESCAPE.0) {
                with(&owner, |watch| {
                    if contains_fullscreen_element(&watch.core) {
                        let verdict = watch.guard.borrow_mut().escape_pressed(Instant::now());
                        watch.act(verdict);
                    }
                });
            }
            Ok(())
        }));
        let owner = Rc::downgrade(&watch);
        let loading = ContentLoadingEventHandler::create(Box::new(move |_, _| {
            with(&owner, Watch::committed);
            Ok(())
        }));
        let owner = Rc::downgrade(&watch);
        let history = HistoryChangedEventHandler::create(Box::new(move |_, _| {
            with(&owner, Watch::history_changed);
            Ok(())
        }));
        // SAFETY: STA-owned core and controller; the handlers hold the watch
        // weakly and are removed before the controller drops.
        unsafe {
            core.add_ContainsFullScreenElementChanged(&screen, &mut installed.screen)?;
            controller.add_AcceleratorKeyPressed(&keys, &mut installed.keys)?;
            core.add_ContentLoading(&loading, &mut installed.loading)?;
            core.add_HistoryChanged(&history, &mut installed.history)?;
        }
        crate::devtools::send(view, "Page.enable", "{}");
        // A page that was already open is taken as it stands.
        watch
            .could_go_forward
            .set(watch.can_go_forward().unwrap_or_default());
        watch.committed();
        watch.history_changed();
        Ok(installed)
    }

    /// The person pressed Back in the browser.
    pub(crate) fn back(&self) {
        self.watch.went_back();
    }

    /// The person stays on the page, or trusts its site.
    pub(crate) fn leave_alone(&self) {
        let held = self.watch.guard.borrow().holds();
        self.watch.guard.borrow_mut().leave_alone();
        if held {
            (self.watch.report)(false);
        }
    }

    /// The sites the person trusts changed.
    pub(crate) fn trust_changed(&self) {
        if self
            .watch
            .page()
            .is_some_and(|page| crate::scam_guard::trusted(&page))
        {
            self.leave_alone();
        }
    }
}

fn with(watch: &Weak<Watch>, act: impl FnOnce(&Rc<Watch>)) {
    if let Some(watch) = watch.upgrade() {
        act(&watch);
    }
}

impl Watch {
    fn listen(
        self: &Rc<Self>,
        event: &str,
        heard: impl Fn(&Rc<Self>, &str) + 'static,
    ) -> windows_core::Result<(ICoreWebView2DevToolsProtocolEventReceiver, i64)> {
        let owner = Rc::downgrade(self);
        let handler =
            DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else {
                    return Ok(());
                };
                let mut parameters = PWSTR::null();
                // SAFETY: the arguments are live for this callback, and the text
                // is ours to free, which take_pwstr does.
                unsafe { args.ParameterObjectAsJson(&mut parameters)? };
                let parameters = webview2_com::take_pwstr(parameters);
                with(&owner, |watch| heard(watch, &parameters));
                Ok(())
            }));
        let mut token = 0_i64;
        // SAFETY: STA-owned core; the handler holds the watch weakly.
        unsafe {
            let receiver = self
                .core
                .GetDevToolsProtocolEventReceiver(&HSTRING::from(event))?;
            receiver.add_DevToolsProtocolEventReceived(&handler, &mut token)?;
            Ok((receiver, token))
        }
    }

    fn page(&self) -> Option<url::Url> {
        let mut source = PWSTR::null();
        // SAFETY: STA-owned core; take_pwstr frees the text.
        unsafe { self.core.Source(&mut source) }.ok()?;
        url::Url::parse(&webview2_com::take_pwstr(source)).ok()
    }

    fn committed(self: &Rc<Self>) {
        self.fresh.set(true);
        // An answer the last document still owed never comes.
        self.reading.set(false);
        let page = self.page();
        let was_holding = self.guard.borrow().holds();
        let verdict = self
            .guard
            .borrow_mut()
            .committed(page.as_ref().and_then(|page| page.host_str()));
        if page.as_ref().is_some_and(crate::scam_guard::trusted) {
            self.guard.borrow_mut().leave_alone();
        }
        if was_holding && !self.guard.borrow().holds() {
            (self.report)(false);
            return;
        }
        self.act(verdict);
    }

    fn can_go_forward(&self) -> Option<bool> {
        let mut forward = BOOL(0);
        // SAFETY: STA-owned core and an initialized out value.
        unsafe { self.core.CanGoForward(&mut forward) }.ok()?;
        Some(forward.as_bool())
    }

    fn history_changed(self: &Rc<Self>) {
        let Some(forward) = self.can_go_forward() else {
            return;
        };
        let before = self.could_go_forward.replace(forward);
        let fresh = self.fresh.replace(false);
        // Back from the end of the list, however it was asked for: the mouse
        // has a button for it that only the page's view hears.
        if forward && !before {
            self.went_back();
        } else if forward && !fresh && self.guard.borrow().flooded() {
            self.look_at_history(true);
        }
        let page = self.page();
        let verdict = self.guard.borrow_mut().history_changed(
            !forward,
            fresh,
            page.as_ref().map_or("", url::Url::as_str),
            Instant::now(),
        );
        self.act(verdict);
    }

    fn went_back(self: &Rc<Self>) {
        self.guard.borrow_mut().back(Instant::now());
        if self.guard.borrow().flooded() {
            self.look_at_history(false);
        }
    }

    /// Asks for the list of a history that is being filled. `moved` when only
    /// the place in it tells whether the person went back.
    fn look_at_history(self: &Rc<Self>, moved: bool) {
        let owner = Rc::downgrade(self);
        crate::devtools::call(
            &self.core,
            "Page.getNavigationHistory",
            "{}",
            move |answer| {
                let Some(history) = answer.as_deref().and_then(crate::history_list::parse) else {
                    return;
                };
                with(&owner, |watch| {
                    let here = history.position();
                    let before = watch.position.replace(here);
                    if moved && here >= before {
                        return;
                    }
                    let mut guard = watch.guard.borrow_mut();
                    if moved {
                        guard.back(Instant::now());
                    }
                    let verdict = guard.went_through(history.repeats());
                    drop(guard);
                    watch.act(verdict);
                });
            },
        );
    }

    fn dialog_opened(self: &Rc<Self>, dialog: Option<Dialog>) {
        let Some(dialog) = dialog else {
            return;
        };
        self.showing.set(Some(dialog));
        if self.guard.borrow().holds() {
            self.answer(dialog);
            return;
        }
        let now = Instant::now();
        let touched = self
            .closed
            .get()
            .is_none_or(|closed| touched_after(idle(), now.duration_since(closed)));
        let verdict = self.guard.borrow_mut().dialog_opened(
            dialog,
            contains_fullscreen_element(&self.core),
            touched,
            now,
        );
        self.act(verdict);
    }

    fn dialog_closed(&self, accepted: bool) {
        let Some(dialog) = self.showing.take() else {
            return;
        };
        let now = Instant::now();
        self.closed.set(Some(now));
        self.guard.borrow_mut().dialog_closed(dialog, accepted, now);
    }

    fn screen_changed(self: &Rc<Self>) {
        if !contains_fullscreen_element(&self.core) {
            return;
        }
        let verdict = self.guard.borrow_mut().screen_taken(Instant::now());
        self.act(verdict);
        let owner = Rc::downgrade(self);
        in_own_world(&self.core, WORLD, POINTER_TAKEN, true, move |taken| {
            if taken == Some(serde_json::Value::Bool(true)) {
                with(&owner, |watch| {
                    let verdict = watch.guard.borrow_mut().pointer_taken();
                    watch.act(verdict);
                });
            }
        });
    }

    fn act(self: &Rc<Self>, verdict: Verdict) {
        match verdict {
            Verdict::Fine => {}
            Verdict::Read => self.read(),
            Verdict::Holds => self.hold(),
        }
    }

    /// Looks at what the page says. A page waiting on a dialog answers once
    /// the dialog is closed.
    fn read(self: &Rc<Self>) {
        if self.reading.replace(true) {
            return;
        }
        let owner = Rc::downgrade(self);
        in_own_world(&self.core, WORLD, &page_text(), false, move |text| {
            with(&owner, |watch| {
                watch.reading.set(false);
                if let Some(text) = text.as_ref().and_then(|text| text.as_str()) {
                    let verdict = watch.guard.borrow_mut().read(text);
                    watch.act(verdict);
                }
            });
        });
    }

    /// Takes the screen from the page, closes its dialog, and says so.
    fn hold(&self) {
        let _ = exit_core(&self.core);
        if let Some(dialog) = self.showing.get() {
            self.answer(dialog);
        }
        (self.report)(true);
    }

    /// Closes a dialog nobody is to see. A page asked to leave is let go.
    fn answer(&self, dialog: Dialog) {
        // Asked again at each dialog of a loop, until it takes hold.
        crate::devtools::call(&self.core, "Runtime.terminateExecution", "{}", |_| {});
        let accept = dialog == Dialog::Leaving;
        crate::devtools::call(
            &self.core,
            "Page.handleJavaScriptDialog",
            &format!(r#"{{"accept":{accept}}}"#),
            |_| {},
        );
    }
}

fn dialog_of(parameters: &str) -> Option<Dialog> {
    let parameters: serde_json::Value = serde_json::from_str(parameters).ok()?;
    match parameters.get("type")?.as_str()? {
        "alert" => Some(Dialog::Alert),
        "confirm" | "prompt" => Some(Dialog::Question),
        "beforeunload" => Some(Dialog::Leaving),
        _ => None,
    }
}

fn accepted(parameters: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(parameters)
        .ok()
        .and_then(|parameters| parameters.get("result")?.as_bool())
        .unwrap_or(false)
}

/// How long the person has not touched the computer.
fn idle() -> Duration {
    let mut last = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: an initialized structure of the size it says.
    if !unsafe { GetLastInputInfo(&mut last) }.as_bool() {
        // Not known: nobody is taken to be away.
        return Duration::ZERO;
    }
    let now = unsafe { GetTickCount() };
    Duration::from_millis(u64::from(now.wrapping_sub(last.dwTime)))
}

/// Whether the person did anything since a dialog closed `since` ago, other
/// than closing it.
fn touched_after(idle: Duration, since: Duration) -> bool {
    idle + ANSWERING < since
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dialog_is_told_by_its_kind_alone() {
        let kind = |kind: &str| {
            dialog_of(&format!(
                r#"{{"type":"{kind}","message":"beforeunload","url":"https://a.example/"}}"#
            ))
        };
        assert_eq!(kind("alert"), Some(Dialog::Alert));
        assert_eq!(kind("confirm"), Some(Dialog::Question));
        assert_eq!(kind("prompt"), Some(Dialog::Question));
        assert_eq!(kind("beforeunload"), Some(Dialog::Leaving));
        for odd in [r#"{"type":"print"}"#, r#"{"type":1}"#, "{}", "not json", ""] {
            assert_eq!(dialog_of(odd), None, "{odd}");
        }
    }

    #[test]
    fn a_closed_dialog_was_accepted_only_when_it_says_so() {
        assert!(accepted(r#"{"result":true,"userInput":""}"#));
        for not in [
            r#"{"result":false}"#,
            r#"{"result":"true"}"#,
            "{}",
            "nothing",
        ] {
            assert!(!accepted(not), "{not}");
        }
    }

    #[test]
    fn closing_a_dialog_is_not_touching_the_page() {
        let ms = Duration::from_millis;
        // The click that closed it, and nothing since.
        assert!(!touched_after(ms(950), ms(1_000)));
        assert!(!touched_after(ms(5_000), ms(1_000)));
        // The pointer moved after it.
        assert!(touched_after(ms(200), ms(1_000)));
        // Too soon after it to tell.
        assert!(!touched_after(ms(0), ms(100)));
    }

    #[test]
    fn what_is_read_is_bounded_and_talks_to_nobody() {
        assert!(page_text().ends_with(&format!(".slice(0, {MAX_TEXT})")));
        for script in [page_text(), POINTER_TAKEN.to_owned()] {
            for reach in [
                "fetch(",
                "postMessage",
                "XMLHttpRequest",
                "localStorage",
                "cookie",
            ] {
                assert!(!script.contains(reach), "{reach}");
            }
        }
    }
}
