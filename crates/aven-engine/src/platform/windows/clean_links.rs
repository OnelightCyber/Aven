//! Clean links on one page view: each load that starts is read, and one to a
//! new page whose address carries trackers is cancelled and started again
//! without them. Registered after Wry's own navigation handler, so a load
//! Wry refused stays refused and this never lets one through.

use std::cell::RefCell;
use std::rc::Rc;

use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2, ICoreWebView2NavigationStartingEventArgs3, COREWEBVIEW2_NAVIGATION_KIND,
    COREWEBVIEW2_NAVIGATION_KIND_NEW_DOCUMENT,
};
use webview2_com::NavigationStartingEventHandler;
use windows::core::{Interface, HSTRING, PWSTR};
use wry::WebViewExtWindows;

use crate::clean_links::{replacement, LastCleaned};

/// The registration on one view, taken away with it.
pub struct LinkCleaner {
    core: ICoreWebView2,
    token: i64,
}

impl Drop for LinkCleaner {
    fn drop(&mut self) {
        // SAFETY: the exact registration on the STA-owned core.
        let _ = unsafe { self.core.remove_NavigationStarting(self.token) };
    }
}

pub fn install_link_cleaner(view: &wry::WebView) -> Option<LinkCleaner> {
    let core = view.webview();
    let target = core.clone();
    let last = Rc::new(RefCell::new(LastCleaned::default()));
    let handler = NavigationStartingEventHandler::create(Box::new(move |_, args| {
        if !crate::clean_links::wanted() {
            return Ok(());
        }
        let Some(args) = args else {
            return Ok(());
        };
        // SAFETY: the event's own arguments, read on the STA during the event.
        let cleaned = unsafe {
            let mut cancelled = windows_core::BOOL::default();
            args.Cancel(&mut cancelled)?;
            if cancelled.as_bool() {
                // Refused already: nothing here may change that.
                return Ok(());
            }
            // A new page, not a reload or a step through history; a runtime
            // too old to say is left alone.
            let new_document = args
                .cast::<ICoreWebView2NavigationStartingEventArgs3>()
                .ok()
                .and_then(|args| {
                    let mut kind = COREWEBVIEW2_NAVIGATION_KIND::default();
                    args.NavigationKind(&mut kind).ok()?;
                    Some(kind == COREWEBVIEW2_NAVIGATION_KIND_NEW_DOCUMENT)
                })
                .unwrap_or(false);
            // A form sending its fields says what it sends; one is never
            // replaced by a plain load, which would lose them.
            let sends_body = args
                .RequestHeaders()
                .ok()
                .map(|headers| {
                    let mut present = windows_core::BOOL::default();
                    headers
                        .Contains(windows::core::w!("Content-Type"), &mut present)
                        .is_err()
                        || present.as_bool()
                })
                .unwrap_or(true);
            let mut uri = PWSTR::null();
            args.Uri(&mut uri)?;
            let Some(uri) = super::take_pwstr_bounded(
                uri,
                super::PAGE_URL_UTF16_LIMIT,
                super::PAGE_URL_UTF8_LIMIT,
            ) else {
                return Ok(());
            };
            let Some(cleaned) = replacement(&uri, new_document, sends_body) else {
                return Ok(());
            };
            if !last.borrow_mut().admit(&cleaned, std::time::Instant::now()) {
                return Ok(());
            }
            cleaned
        };
        // Started again from a later turn of the loop, outside this event.
        // Without a timer to do it, the load goes on as it was.
        let core = target.clone();
        let Some(timer) =
            super::schedule_browser_timeout(std::time::Duration::from_millis(1), move || {
                // SAFETY: STA-owned core; a view closed meanwhile refuses.
                let _ = unsafe { core.Navigate(&HSTRING::from(cleaned.as_str())) };
            })
        else {
            return Ok(());
        };
        // The one-shot timer owns its callback until it fires.
        std::mem::forget(timer);
        // SAFETY: the event's own arguments, during the event.
        unsafe { args.SetCancel(true) }
    }));
    let mut token = 0_i64;
    // SAFETY: STA-owned core; the handler is removed when the cleaner drops,
    // before the controller does.
    unsafe { core.add_NavigationStarting(&handler, &mut token) }.ok()?;
    Some(LinkCleaner { core, token })
}
