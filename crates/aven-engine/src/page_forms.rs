//! Sign-ins and address forms on a person's own pages: when one is sent or
//! stopped at, native is told, and may fill what the person then asks for.
//!
//! A small script runs in a world of its own in the top document of an
//! encrypted page, once that document is read. It reaches native through a
//! channel with an unpredictable name that exists in that world only and is
//! gone once the script holds it, so a page can neither see it nor speak
//! through it. The page still decides what its fields say: everything
//! reported is untrusted, bounded and checked here. It carries passwords,
//! which are wiped from memory once let go, never printed and never logged.
//!
//! Private windows are not watched, nor are frames, nor pages an agent opened.

use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

use aven_core::ids::{ItemId, ProfileId};
use zeroize::Zeroizing;

const MAX_ORIGIN: usize = 512;
const MAX_NAME: usize = 1_024 * 4;
const MAX_SECRET: usize = 4_096 * 4;
/// The most one report may weigh: a name and a password at their longest,
/// written as JSON.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
const MAX_REPORT: usize = 48 * 1024;

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
const SOURCE: &str = include_str!("platform/page_forms.js");

/// What happened on a page.
pub enum PageForm {
    /// A document was read; whether it asks for a password.
    Ready { secret: bool },
    /// A name was sent alone: the first of two steps.
    Name { name: String },
    /// A sign-in was sent. `sure` when the page sent a form; otherwise a
    /// key or a click that may have.
    Sent {
        name: String,
        secret: Zeroizing<String>,
        sure: bool,
    },
    /// The password's field left the page after a sign-in was sent.
    Gone,
    /// The person stopped at a sign-in's field.
    Login,
    /// The person stopped where a new password is chosen. `most` is the
    /// longest the field takes, or zero.
    New { most: u32 },
    /// The person stopped at a field of an address form.
    Address,
    /// The tab's page is closed.
    Closed,
}

impl fmt::Debug for PageForm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Ready { .. } => "Ready",
            Self::Name { .. } => "Name(redacted)",
            Self::Sent { .. } => "Sent(redacted)",
            Self::Gone => "Gone",
            Self::Login => "Login",
            Self::New { .. } => "New",
            Self::Address => "Address",
            Self::Closed => "Closed",
        })
    }
}

/// One report, with where it comes from as the browser knows it.
#[derive(Debug)]
pub struct PageFormReport {
    pub tab: ItemId,
    pub profile: ProfileId,
    /// The document's origin, without a trailing slash; empty when closed.
    pub origin: String,
    pub form: PageForm,
}

/// What the person asked the page to be filled with, or asked about.
pub enum PageFormCall {
    /// Puts a password where a new one is being chosen.
    Password(Zeroizing<String>),
    /// The name typed beside the password being chosen.
    Name,
    /// Fills the address form stopped at. JSON text of the address.
    Address(Zeroizing<String>),
}

static WANTED: AtomicBool = AtomicBool::new(false);
static KEEPS_PASSWORDS: AtomicBool = AtomicBool::new(false);
static SINK: OnceLock<fn(PageFormReport)> = OnceLock::new();

/// Who is told. Set once, before any page is made; it runs on the UI thread
/// and must only hand the report on.
pub fn set_sink(sink: fn(PageFormReport)) {
    let _ = SINK.set(sink);
}

/// What pages are watched for, from their next document on. Returns whether
/// who asks about passwords changed.
pub(crate) fn set_wanted(passwords: bool, addresses: bool) -> bool {
    WANTED.store(passwords || addresses, Ordering::Relaxed);
    KEEPS_PASSWORDS.swap(passwords, Ordering::Relaxed) != passwords
}

/// Whether Aven asks to keep passwords, so that the engine's own store does
/// not ask as well.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn keeps_passwords() -> bool {
    KEEPS_PASSWORDS.load(Ordering::Relaxed)
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn wanted() -> bool {
    WANTED.load(Ordering::Relaxed) && SINK.get().is_some()
}

/// Turns the engine's own form filling on for a person's view, and its
/// asking to save passwords on or off. Off, it still fills the passwords it
/// was given before.
#[cfg(target_os = "windows")]
pub(crate) fn engine_autofill(view: &wry::WebView, asks: bool) -> windows_core::Result<()> {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Settings4;
    use windows_core::Interface as _;
    use wry::WebViewExtWindows as _;
    // SAFETY: a live view's settings, on its own thread.
    unsafe {
        let settings = view
            .webview()
            .Settings()?
            .cast::<ICoreWebView2Settings4>()?;
        settings.SetIsPasswordAutosaveEnabled(asks)?;
        settings.SetIsGeneralAutofillEnabled(true)
    }
}

/// The origin of an encrypted address, as a page's own `location.origin`
/// writes it; none for any other.
fn origin_of(address: &str) -> Option<String> {
    let page = url::Url::parse(address).ok()?;
    (page.scheme() == "https" && page.host_str().is_some())
        .then(|| page.origin().ascii_serialization())
        .filter(|origin| origin.len() <= MAX_ORIGIN)
}

/// What a page's script said, checked: from the document the browser has at
/// `origin`, and within bounds.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn heard(payload: &str, origin: &str) -> Option<PageForm> {
    if payload.len() > MAX_REPORT {
        return None;
    }
    let serde_json::Value::Object(mut said) = serde_json::from_str(payload).ok()? else {
        return None;
    };
    // Taken out rather than copied: a password is held in one place.
    let mut text = |key: &str| match said.remove(key) {
        Some(serde_json::Value::String(text)) => Some(text),
        _ => None,
    };
    if text("origin")? != origin {
        return None;
    }
    let kind = text("kind")?;
    let name = text("name");
    let secret = text("secret").map(Zeroizing::new);
    let flag = |key: &str| said.get(key).and_then(serde_json::Value::as_bool);
    Some(match kind.as_str() {
        "ready" => PageForm::Ready {
            secret: flag("asks")?,
        },
        "name" => {
            let name = name.filter(|name| !name.is_empty() && name.len() <= MAX_NAME)?;
            PageForm::Name { name }
        }
        "sent" => PageForm::Sent {
            name: name.filter(|name| name.len() <= MAX_NAME)?,
            secret: secret.filter(|secret| !secret.is_empty() && secret.len() <= MAX_SECRET)?,
            sure: flag("sure")?,
        },
        "gone" => PageForm::Gone,
        "login" => PageForm::Login,
        "new" => PageForm::New {
            most: u32::try_from(said.get("most")?.as_u64()?).ok()?,
        },
        "address" => PageForm::Address,
        _ => return None,
    })
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn quoted(text: &str) -> Zeroizing<String> {
    Zeroizing::new(serde_json::Value::from(text).to_string())
}

/// The script for one document, told the name of its channel.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn script(channel: &str) -> String {
    SOURCE.replace("__CHANNEL__", &quoted(channel))
}

/// The expression that carries out `call` in the document's own world. It
/// does nothing unless the document is still at `origin`.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn expression(call: &PageFormCall, origin: &str) -> Option<Zeroizing<String>> {
    let origin = quoted(origin);
    let origin = origin.as_str();
    Some(Zeroizing::new(match call {
        PageFormCall::Password(secret) => {
            let secret = quoted(secret);
            format!(
                "globalThis.__avenForms?.password({origin}, {}) ?? false",
                secret.as_str()
            )
        }
        PageFormCall::Name => format!("globalThis.__avenForms?.name({origin}) ?? \"\""),
        PageFormCall::Address(address) => {
            // Read and written again: only data ever reaches the script.
            let address: serde_json::Value = serde_json::from_str(address).ok()?;
            address.is_object().then_some(())?;
            format!("globalThis.__avenForms?.address({origin}, {address}) ?? false")
        }
    }))
}

#[cfg(target_os = "windows")]
mod native {
    use std::cell::RefCell;
    use std::collections::HashMap;

    use aven_core::ids::{ItemId, ProfileId};
    use webview2_com::DOMContentLoadedEventHandler;
    use webview2_com::DevToolsProtocolEventReceivedEventHandler;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2, ICoreWebView2DevToolsProtocolEventReceiver, ICoreWebView2_2,
    };
    use windows_core::{Interface, HSTRING, PWSTR};
    use wry::WebViewExtWindows;

    use super::{expression, heard, origin_of, script, PageForm, PageFormCall, PageFormReport};

    /// The document a tab shows, once its script runs.
    struct Document {
        channel: String,
        origin: String,
        context: i64,
    }

    /// A view watched, for as long as it lives.
    struct Watch {
        profile: ProfileId,
        core: ICoreWebView2_2,
        loaded: i64,
        said: Option<(ICoreWebView2DevToolsProtocolEventReceiver, i64)>,
        document: Option<Document>,
        /// The newest document asked about: an older one's answer is late.
        turn: u64,
    }

    impl Drop for Watch {
        fn drop(&mut self) {
            // SAFETY: live interfaces on their own thread, and the exact
            // tokens their successful adds returned, given back once.
            unsafe {
                let _ = self.core.remove_DOMContentLoaded(self.loaded);
                if let Some((receiver, token)) = &self.said {
                    let _ = receiver.remove_DevToolsProtocolEventReceived(*token);
                }
            }
        }
    }

    thread_local! {
        /// Views live on this thread only.
        static WATCHES: RefCell<HashMap<ItemId, Watch>> = RefCell::new(HashMap::new());
    }

    fn with_watch<T>(tab: ItemId, apply: impl FnOnce(&mut Watch) -> T) -> Option<T> {
        WATCHES.with(|watches| watches.borrow_mut().get_mut(&tab).map(apply))
    }

    fn tell(tab: ItemId, profile: ProfileId, origin: String, form: PageForm) {
        if let Some(sink) = super::SINK.get() {
            sink(PageFormReport {
                tab,
                profile,
                origin,
                form,
            });
        }
    }

    /// Watches the pages of a view, from its next document on.
    pub(crate) fn watch(tab: ItemId, view: &wry::WebView, profile: ProfileId) {
        let Ok(core) = view.webview().cast::<ICoreWebView2_2>() else {
            return;
        };
        let loaded = DOMContentLoadedEventHandler::create(Box::new(move |core, _| {
            if let Some(core) = core {
                follow(tab, &core);
            }
            Ok(())
        }));
        let mut token = 0_i64;
        // SAFETY: a live view's interface on its own thread, and exact out
        // storage; the registration is taken back when the watch is dropped.
        if unsafe { core.add_DOMContentLoaded(&loaded, &mut token) }.is_err() {
            return;
        }
        let said = listen(tab, &core);
        let old = WATCHES.with(|watches| {
            watches.borrow_mut().insert(
                tab,
                Watch {
                    profile,
                    core,
                    loaded: token,
                    said,
                    document: None,
                    turn: 0,
                },
            )
        });
        drop(old);
    }

    /// The view is gone.
    pub(crate) fn forget(tab: ItemId) {
        let watch = WATCHES.with(|watches| watches.borrow_mut().remove(&tab));
        if let Some(watch) = watch {
            tell(tab, watch.profile, String::new(), PageForm::Closed);
        }
    }

    fn listen(
        tab: ItemId,
        core: &ICoreWebView2,
    ) -> Option<(ICoreWebView2DevToolsProtocolEventReceiver, i64)> {
        // SAFETY: a live interface and a valid name, for this call.
        let receiver = unsafe {
            core.GetDevToolsProtocolEventReceiver(&HSTRING::from("Runtime.bindingCalled"))
        }
        .ok()?;
        let handler =
            DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else {
                    return Ok(());
                };
                let mut raw = PWSTR::null();
                // SAFETY: a live argument interface and initialized out
                // storage, which the bounded helper frees exactly once.
                if unsafe { args.ParameterObjectAsJson(&mut raw) }.is_err() {
                    return Ok(());
                }
                // The payload is JSON inside JSON: at most twice as long.
                let bound = super::MAX_REPORT * 2 + 1_024;
                if let Some(event) = crate::platform::imp::take_pwstr_bounded(raw, bound, bound) {
                    said(tab, &zeroize::Zeroizing::new(event));
                }
                Ok(())
            }));
        let mut token = 0_i64;
        // SAFETY: as above.
        unsafe { receiver.add_DevToolsProtocolEventReceived(&handler, &mut token) }.ok()?;
        Some((receiver, token))
    }

    /// Something was said through a channel: only the tab's own document's
    /// is heard, others belong to other features or to a page that left.
    fn said(tab: ItemId, event: &str) {
        let Ok(serde_json::Value::Object(mut called)) = serde_json::from_str(event) else {
            return;
        };
        let (Some(serde_json::Value::String(name)), Some(serde_json::Value::String(payload))) =
            (called.remove("name"), called.remove("payload"))
        else {
            return;
        };
        let payload = zeroize::Zeroizing::new(payload);
        let Some(Some((profile, origin))) = with_watch(tab, |watch| {
            let document = watch.document.as_ref()?;
            (document.channel == name).then(|| (watch.profile, document.origin.clone()))
        }) else {
            return;
        };
        if let Some(form) = heard(&payload, &origin) {
            tell(tab, profile, origin, form);
        }
    }

    /// A document was read: the script joins it when it is an encrypted
    /// page's.
    fn follow(tab: ItemId, core: &ICoreWebView2) {
        let mut raw = PWSTR::null();
        // SAFETY: a live interface and initialized out storage, freed once
        // by the bounded helper.
        let source = unsafe { core.Source(&mut raw) }
            .ok()
            .and_then(|()| crate::platform::imp::take_pwstr_bounded(raw, 16_384, 16_384));
        let origin = source.as_deref().and_then(origin_of);
        let Some(turn) = with_watch(tab, |watch| {
            watch.document = None;
            watch.turn = watch.turn.wrapping_add(1);
            watch.turn
        }) else {
            return;
        };
        let Some(origin) = origin.filter(|_| super::wanted()) else {
            return;
        };
        let Ok(channel) = windows_core::GUID::new().map(|id| format!("aven{:032x}", id.to_u128()))
        else {
            return;
        };
        let current = move || with_watch(tab, |watch| watch.turn == turn) == Some(true);
        let next = core.clone();
        crate::devtools::call(core, "Page.getFrameTree", "{}", move |answer| {
            let frame = answer.filter(|_| current()).and_then(|answer| {
                let answer: serde_json::Value = serde_json::from_str(&answer).ok()?;
                Some(answer.pointer("/frameTree/frame/id")?.as_str()?.to_owned())
            });
            let Some(frame) = frame else {
                return;
            };
            // The world the consent script runs in, when it does: a world
            // costs memory in every page, and both are Aven's own.
            let world = serde_json::json!({
                "frameId": frame,
                "worldName": crate::consent::WORLD,
            })
            .to_string();
            let last = next.clone();
            crate::devtools::call(&next, "Page.createIsolatedWorld", &world, move |answer| {
                let context = answer.filter(|_| current()).and_then(|answer| {
                    let answer: serde_json::Value = serde_json::from_str(&answer).ok()?;
                    answer
                        .get("executionContextId")?
                        .as_i64()
                        .filter(|id| *id > 0)
                });
                if let Some(context) = context {
                    join(tab, &last, channel, origin, context);
                }
            });
        });
    }

    /// Gives the document its channel, then its script: DevTools carries
    /// requests out in the order they are made.
    fn join(tab: ItemId, core: &ICoreWebView2, channel: String, origin: String, context: i64) {
        let binding = serde_json::json!({
            "name": channel,
            "executionContextId": context,
        })
        .to_string();
        let program = serde_json::json!({
            "expression": script(&channel),
            "contextId": context,
            "includeCommandLineAPI": false,
        })
        .to_string();
        // Known before the script runs: it speaks as soon as it does.
        with_watch(tab, |watch| {
            watch.document = Some(Document {
                channel,
                origin,
                context,
            });
        });
        crate::devtools::call(core, "Runtime.addBinding", &binding, |_| {});
        crate::devtools::call(core, "Runtime.evaluate", &program, |_| {});
    }

    /// Carries out `call` in the document `tab` shows, when that is still
    /// one at `origin`.
    pub(crate) fn ask(
        tab: ItemId,
        origin: &str,
        call: &PageFormCall,
        done: impl FnOnce(Option<serde_json::Value>) + 'static,
    ) {
        let found = with_watch(tab, |watch| {
            let document = watch.document.as_ref()?;
            (document.origin == origin).then(|| (watch.core.clone(), document.context))
        });
        let (Some(Some((core, context))), Some(expression)) = (found, expression(call, origin))
        else {
            return done(None);
        };
        let parameters = zeroize::Zeroizing::new(
            serde_json::json!({
                "expression": expression.as_str(),
                "contextId": context,
                "includeCommandLineAPI": false,
                "returnByValue": true,
            })
            .to_string(),
        );
        crate::devtools::call(&core, "Runtime.evaluate", &parameters, move |answer| {
            done(answer.and_then(|answer| {
                let answer: serde_json::Value = serde_json::from_str(&answer).ok()?;
                answer.pointer("/result/value").cloned()
            }));
        });
    }
}

#[cfg(target_os = "windows")]
pub(crate) use native::{ask, forget, watch};

#[cfg(test)]
mod tests {
    use super::*;

    const HERE: &str = "https://site.test";

    #[test]
    fn a_sign_in_is_heard_from_the_document_the_browser_has() {
        let said = r#"{"kind":"sent","origin":"https://site.test","name":"me","secret":"p\"w","sure":true}"#;
        let Some(PageForm::Sent { name, secret, sure }) = heard(said, HERE) else {
            panic!("a sign-in");
        };
        assert_eq!((name.as_str(), secret.as_str(), sure), ("me", "p\"w", true));
        // Said by a document from elsewhere, or by nobody Aven knows.
        assert!(heard(said, "https://other.test").is_none());
        assert!(heard(said, "").is_none());
    }

    #[test]
    fn what_is_malformed_or_too_long_is_not_heard() {
        for said in [
            "",
            "null",
            "[]",
            r#"{"origin":"https://site.test"}"#,
            r#"{"kind":"open_vault","origin":"https://site.test"}"#,
            r#"{"kind":"sent","origin":"https://site.test","name":"me","secret":"","sure":true}"#,
            r#"{"kind":"sent","origin":"https://site.test","name":"me","sure":true}"#,
            r#"{"kind":"name","origin":"https://site.test","name":""}"#,
            r#"{"kind":"new","origin":"https://site.test","most":-1}"#,
        ] {
            assert!(heard(said, HERE).is_none(), "{said}");
        }
        let long = |name: usize, secret: usize| {
            serde_json::json!({
                "kind": "sent", "origin": HERE, "sure": true,
                "name": "n".repeat(name), "secret": "s".repeat(secret),
            })
            .to_string()
        };
        assert!(heard(&long(1_024, 4_096), HERE).is_some());
        assert!(heard(&long(MAX_NAME + 1, 8), HERE).is_none());
        assert!(heard(&long(8, MAX_SECRET + 1), HERE).is_none());
        assert!(heard(&long(8, MAX_REPORT), HERE).is_none());
    }

    #[test]
    fn only_encrypted_pages_are_followed() {
        assert_eq!(
            origin_of("https://Site.test:443/login?next=1").as_deref(),
            Some("https://site.test")
        );
        assert_eq!(
            origin_of("https://site.test:8443/").as_deref(),
            Some("https://site.test:8443")
        );
        for address in [
            "http://site.test/",
            "file:///C:/login.html",
            "about:blank",
            "data:text/html,x",
            "",
        ] {
            assert!(origin_of(address).is_none(), "{address}");
        }
    }

    #[test]
    fn what_is_filled_reaches_the_script_as_data() {
        let secret = Zeroizing::new("a\"); steal(\"".to_owned());
        let call = expression(&PageFormCall::Password(secret), HERE).expect("expression");
        assert_eq!(
            call.as_str(),
            r#"globalThis.__avenForms?.password("https://site.test", "a\"); steal(\"") ?? false"#
        );
        let address = Zeroizing::new(r#"{"city":"Li\"lle"}"#.to_owned());
        assert_eq!(
            expression(&PageFormCall::Address(address), HERE)
                .expect("expression")
                .as_str(),
            r#"globalThis.__avenForms?.address("https://site.test", {"city":"Li\"lle"}) ?? false"#
        );
        for text in ["steal()", "[1]", "\"text\"", ""] {
            let call = PageFormCall::Address(Zeroizing::new(text.to_owned()));
            assert!(expression(&call, HERE).is_none(), "{text}");
        }
    }

    #[test]
    fn a_report_never_prints_what_it_holds() {
        let report = PageFormReport {
            tab: ItemId::generate(),
            profile: ProfileId::generate(),
            origin: HERE.into(),
            form: PageForm::Sent {
                name: "me@site.test".into(),
                secret: Zeroizing::new("hunter2".into()),
                sure: true,
            },
        };
        let printed = format!("{report:?}");
        assert!(!printed.contains("hunter2") && !printed.contains("me@site.test"));
    }

    #[test]
    fn the_channel_is_named_once_and_taken_before_anything_else() {
        let program = script("avenabc");
        assert!(!program.contains("__CHANNEL__"));
        let taken = program
            .find("const report = globalThis[\"avenabc\"]")
            .unwrap();
        let removed = program.find("delete globalThis[\"avenabc\"]").unwrap();
        assert!(taken < removed && removed < program.find("addEventListener").unwrap());
    }
}
