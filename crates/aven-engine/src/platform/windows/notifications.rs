//! What a page's `new Notification()` does. WebView2 shows it itself, under
//! the site's name, unless Aven holds notifications back at that moment.
use std::sync::atomic::AtomicBool;
use std::sync::Weak;

use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_24;
use webview2_com::{take_pwstr, NotificationReceivedEventHandler};
use windows_core::{Interface, PWSTR};
use wry::WebViewExtWindows;

pub struct NotificationObserver {
    core: ICoreWebView2_24,
    token: i64,
}

impl Drop for NotificationObserver {
    fn drop(&mut self) {
        // SAFETY: the exact registration on the STA-owned core.
        let _ = unsafe { self.core.remove_NotificationReceived(self.token) };
    }
}

/// Watches the notifications of one view. `private` gives the view's own token
/// when it is a private tab. `None` when this WebView2 runtime predates the
/// event: notifications then show as they always did.
pub fn install_notification_observer(
    view: &wry::WebView,
    private: impl Fn() -> Option<Weak<AtomicBool>> + 'static,
) -> Option<NotificationObserver> {
    let core = view.webview().cast::<ICoreWebView2_24>().ok()?;
    let handler = NotificationReceivedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args.filter(|_| crate::held_notifications::holding()) else {
            return Ok(());
        };
        let read = |get: &dyn Fn(*mut PWSTR) -> windows_core::Result<()>| {
            let mut text = PWSTR::null();
            get(&mut text)
                .map(|()| take_pwstr(text))
                .unwrap_or_default()
        };
        // SAFETY: getters on the event's own objects, into values owned here;
        // each string is freed by take_pwstr. No deferral is taken, which
        // would stop the page's script for as long as it was held.
        unsafe {
            let origin = read(&|text| args.SenderOrigin(text));
            let (tag, title, body) = match args.Notification() {
                Ok(raised) => (
                    read(&|text| raised.Tag(text)),
                    read(&|text| raised.Title(text)),
                    read(&|text| raised.Body(text)),
                ),
                Err(_) => Default::default(),
            };
            if crate::held_notifications::raise(&origin, tag, &title, &body, private()) {
                args.SetHandled(true)?;
            }
        }
        Ok(())
    }));
    let mut token = 0_i64;
    // SAFETY: STA-owned core; the handler captures neither the core nor the
    // WebView and is removed before the controller drops.
    unsafe { core.add_NotificationReceived(&handler, &mut token) }.ok()?;
    Some(NotificationObserver { core, token })
}
