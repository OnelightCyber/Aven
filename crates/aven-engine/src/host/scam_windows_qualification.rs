//! Opt-in check of the scam guard against real pages, from a server on this
//! computer and in a profile that is thrown away.
use std::cell::RefCell;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::rc::Rc;
use std::time::{Duration, Instant};

use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_SHOWNOACTIVATE};
use wry::{WebViewBuilder, WebViewExtWindows};

use super::browser_windows_qualification::{protocol, until, Host};
use crate::platform::imp::ScamWatch;

const LOOP: &str = "<script>setTimeout(()=>{while(true)alert('stay')},300)</script>";
const TRAP: &str = "<script>addEventListener('popstate',()=>history.pushState(1,''))</script>";

/// Serves the two pages to any name this computer has.
fn serve() -> u16 {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    // Ends with the test's process.
    std::thread::spawn(move || {
        for socket in listener.incoming() {
            let Ok(mut socket) = socket else { continue };
            let _ = socket.set_read_timeout(Some(Duration::from_secs(2)));
            let mut request = [0; 4096];
            let count = socket.read(&mut request).unwrap_or(0);
            let request = String::from_utf8_lossy(&request[..count]);
            let script = match request.split(' ').nth(1) {
                Some("/loop") => LOOP,
                Some("/trap") => TRAP,
                _ => "",
            };
            let body = format!("<!doctype html><title>Fixture</title><p>Fixture</p>{script}");
            let _ = write!(
                socket,
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\n\
                 Connection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    port
}

struct Tab {
    view: wry::WebView,
    watch: ScamWatch,
    reports: Rc<RefCell<Vec<bool>>>,
    loaded: Rc<RefCell<String>>,
    /// The site that holds the person, and the one they came from.
    trap: String,
    home: String,
}

impl Tab {
    fn open(&self, url: &str) {
        self.loaded.borrow_mut().clear();
        self.view.load_url(url).unwrap();
        until(|| *self.loaded.borrow() == url);
    }

    /// Runs a script as if the person had clicked, and waits for it.
    fn click(&self, script: &str) -> serde_json::Value {
        let answer = protocol(
            &self.view,
            "Runtime.evaluate",
            serde_json::json!({
                "expression": script, "userGesture": true,
                "awaitPromise": true, "returnByValue": true
            }),
        );
        assert!(answer.get("exceptionDetails").is_none(), "{answer}");
        answer["result"]["value"].clone()
    }

    /// Closes whatever dialog shows, as the person would.
    fn dismiss(&self) {
        crate::devtools::call(
            &self.view.webview(),
            "Page.handleJavaScriptDialog",
            r#"{"accept":false}"#,
            |_| {},
        );
    }

    fn wait(&self, time: Duration) {
        let end = Instant::now() + time;
        until(|| Instant::now() >= end);
    }

    fn back(&self) {
        unsafe { self.view.webview().GoBack() }.unwrap();
        self.wait(Duration::from_millis(700));
    }

    fn fills_screen(&self) -> bool {
        let mut fills = windows_core::BOOL(0);
        unsafe { self.view.webview().ContainsFullScreenElement(&mut fills) }.unwrap();
        fills.as_bool()
    }

    fn told(&self) -> Vec<bool> {
        std::mem::take(&mut self.reports.borrow_mut())
    }

    /// Dismisses the page's dialogs until the guard has had enough of them.
    fn dismiss_until_held(&self) {
        let mut next = Instant::now();
        until(|| {
            if Instant::now() >= next {
                next = Instant::now() + Duration::from_millis(200);
                self.dismiss();
            }
            !self.reports.borrow().is_empty()
        });
        assert_eq!(self.told(), [true]);
    }
}

fn tab(host: &Host, context: &mut wry::WebContext) -> Tab {
    let port = serve();
    let loaded = Rc::new(RefCell::new(String::new()));
    let page_loaded = loaded.clone();
    let view = WebViewBuilder::new_with_web_context(context)
        .with_visible(true)
        .with_focused(false)
        .with_devtools(false)
        .with_url("about:blank")
        .with_on_page_load_handler(move |event, url| {
            if matches!(event, wry::PageLoadEvent::Finished) {
                *page_loaded.borrow_mut() = url;
            }
        })
        .build_as_child(host)
        .unwrap();
    until(|| !loaded.borrow().is_empty());
    // As a person's tab is made.
    unsafe {
        view.webview()
            .Settings()
            .unwrap()
            .SetAreDefaultScriptDialogsEnabled(true)
            .unwrap();
    }
    let reports = Rc::new(RefCell::new(Vec::new()));
    let reported = reports.clone();
    let watch =
        ScamWatch::install(&view, move |holding| reported.borrow_mut().push(holding)).unwrap();
    Tab {
        view,
        watch,
        reports,
        loaded,
        trap: format!("http://localhost:{port}/"),
        home: format!("http://127.0.0.1:{port}/"),
    }
}

#[test]
#[ignore = "requires installed WebView2; uses a disposable profile and loopback pages"]
fn a_real_page_that_holds_the_person_is_stopped_and_an_ordinary_one_is_not() {
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap() };
    let profile = tempfile::tempdir().unwrap();
    let host = Host::new();
    unsafe {
        let _ = ShowWindow(host.0, SW_SHOWNOACTIVATE);
    }
    let mut context = wry::WebContext::new(Some(profile.path().to_owned()));
    let tab = tab(&host, &mut context);

    // What ordinary pages do: a few dialogs, full screen and the pointer, and
    // steps to go back through.
    tab.open(&format!("{}app", tab.trap));
    for _ in 0..3 {
        tab.click("void setTimeout(()=>confirm('Delete?'),50)");
        tab.wait(Duration::from_millis(400));
        tab.dismiss();
        tab.wait(Duration::from_millis(600));
    }
    tab.click(
        "document.documentElement.requestFullscreen().then(()=>{document.body.requestPointerLock()})",
    );
    until(|| tab.fills_screen());
    tab.wait(Duration::from_millis(500));
    tab.click("document.exitFullscreen()");
    until(|| !tab.fills_screen());
    for step in 0..4 {
        tab.click(&format!("history.pushState(0,'','?step={step}')"));
    }
    for _ in 0..4 {
        tab.back();
    }
    assert_eq!(tab.told(), [] as [bool; 0]);
    println!("SCAM ordinary page left alone");

    // Dialogs without end: stopped, and the page answers again.
    tab.open(&tab.home);
    tab.open(&format!("{}loop", tab.trap));
    tab.dismiss_until_held();
    let held = Instant::now();
    assert_eq!(tab.click("document.title"), "Fixture");
    println!("SCAM loop ended after {:?}", held.elapsed());
    // Whatever it opens now is closed at once, and tells nothing more.
    tab.click("void setTimeout(()=>{window.answer=confirm('again')},10)");
    tab.wait(Duration::from_millis(500));
    assert_eq!(tab.click("window.answer"), false);
    assert_eq!(tab.told(), [] as [bool; 0]);
    // On another site the hold is over.
    tab.open(&tab.home);
    assert_eq!(tab.told(), [false]);

    // Dialogs over the full screen it took.
    tab.open(&format!("{}app", tab.trap));
    tab.click("document.documentElement.requestFullscreen()");
    until(|| tab.fills_screen());
    tab.click("void setInterval(()=>confirm('stay'),400)");
    tab.dismiss_until_held();
    until(|| !tab.fills_screen());
    println!("SCAM full screen taken back");
    // The person stays: it is left alone, dialogs and all.
    tab.watch.leave_alone();
    assert_eq!(tab.told(), [false]);
    for _ in 0..12 {
        tab.wait(Duration::from_millis(200));
        tab.dismiss();
    }
    assert_eq!(tab.told(), [] as [bool; 0]);
    tab.open(&tab.home);

    // Back undone each time.
    tab.open(&format!("{}trap", tab.trap));
    tab.click("history.pushState(1,'')");
    for _ in 0..3 {
        assert_eq!(tab.told(), [] as [bool; 0]);
        // Chromium goes past entries added without a click.
        tab.click("1");
        tab.back();
    }
    assert_eq!(tab.told(), [true]);
    println!("SCAM Back undone");
    tab.open(&tab.home);
    assert_eq!(tab.told(), [false]);

    // A history filled with one page.
    tab.open(&format!("{}app", tab.trap));
    tab.click("for(let n=0;n<40;n++)history.pushState(n,'')");
    for _ in 0..3 {
        assert_eq!(tab.told(), [] as [bool; 0]);
        tab.back();
    }
    assert_eq!(tab.told(), [true]);
    println!("SCAM flooded history");
}
