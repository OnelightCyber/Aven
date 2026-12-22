//! What the person does with the page in front from Aven's own controls: a
//! picture of it, and its article shown alone. Neither has a part in the
//! assistant's reader: both work with the assistant switched off.

use aven_core::ids::ItemId;
use aven_core::ports::engine::{ReaderDone, ScreenshotDone};
use aven_core::reader_mode::{Action, Look, State};
use aven_core::screenshot::{Area, Refusal};
use wry::WebViewExtWindows as _;

use super::EngineHost;
use crate::devtools;

/// Hands the browser's answer over. Decoding a picture takes as long as it is
/// large, so it is done off the thread the windows run on.
fn finish(answer: Option<String>, cut: bool, moved: bool, done: ScreenshotDone) {
    if moved {
        return done(Err(Refusal::Moved));
    }
    // A thread that cannot be had drops `done`, which the caller reads as a
    // picture that failed.
    let _ = std::thread::Builder::new()
        .name("screenshot".into())
        .spawn(move || done(crate::screenshot::picture(answer.as_deref(), cut)));
}

impl EngineHost {
    /// Takes a picture of the page `id` shows. A page that went elsewhere
    /// while it was taken gives none: it would not be the one asked for.
    pub(crate) fn take_screenshot(&self, id: ItemId, area: Area, done: ScreenshotDone) {
        let Some(view) = self.views.get(&id) else {
            return done(Err(Refusal::Asleep));
        };
        let mut visible = windows_core::BOOL::default();
        // SAFETY: a live controller on its own thread and an initialized out
        // value.
        let known = unsafe { view.view.controller().IsVisible(&mut visible) }.is_ok();
        // The browser draws nothing for a page that is not on screen, and
        // would never answer.
        if !known || !visible.as_bool() || self.dormant.contains(&id) {
            return done(Err(Refusal::Hidden));
        }
        let navigation = view.navigation.clone();
        let Some((epoch, address)) = navigation.committed_snapshot() else {
            return done(Err(Refusal::Moved));
        };
        let moved = move || !navigation.matches_committed_snapshot(epoch, &address);
        let core = view.view.webview();
        if area == Area::Visible {
            let request = crate::screenshot::visible_request();
            return devtools::call(&core, "Page.captureScreenshot", &request, move |answer| {
                finish(answer, false, moved(), done);
            });
        }
        let again = core.clone();
        devtools::call(&core, "Page.getLayoutMetrics", "{}", move |metrics| {
            let Some(request) = crate::screenshot::whole_request(metrics.as_deref()) else {
                return done(Err(Refusal::Failed));
            };
            let cut = request.cut;
            devtools::call(
                &again,
                "Page.captureScreenshot",
                &request.parameters,
                move |answer| finish(answer, cut, moved(), done),
            );
        });
    }

    /// Shows the article of the page `id` shows, leaves it, or says where
    /// the reader is.
    pub(crate) fn reader_mode(
        &self,
        id: ItemId,
        action: Action,
        look: Look,
        close: &str,
        done: ReaderDone,
    ) {
        let Some(view) = self.views.get(&id) else {
            return done(State::Unavailable);
        };
        let expression = crate::reader_mode::expression(action, look, close);
        devtools::evaluate_in(
            &view.view.webview(),
            crate::reader_mode::WORLD,
            move |context| crate::reader_mode::parameters(&expression, context),
            move |answer| done(crate::reader_mode::state_of(answer.as_deref())),
        );
    }

    /// Sets every article shown the way the person now wants it. A page that
    /// shows none has nothing to set.
    pub(crate) fn apply_reader_look(&self, look: Look) {
        for (id, view) in &self.views {
            if self.dormant.contains(id) {
                continue;
            }
            let expression = crate::reader_mode::restyling(look);
            devtools::evaluate_in(
                &view.view.webview(),
                crate::reader_mode::WORLD,
                move |context| crate::reader_mode::parameters(&expression, context),
                |_| {},
            );
        }
    }
}
