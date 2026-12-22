//! A request to a view's own DevTools channel that expects no answer. The
//! browser carries it out: nothing is evaluated in the page.

/// A request whose answer is wanted. `done` gets the result as JSON text, or
/// none when the browser refused it. When the request cannot even be made,
/// `done` is dropped unrun: a caller waiting on it sees its channel close.
#[cfg(target_os = "windows")]
pub(crate) fn call(
    core: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2,
    method: &str,
    parameters: &str,
    done: impl FnOnce(Option<String>) + 'static,
) {
    use webview2_com::CallDevToolsProtocolMethodCompletedHandler;
    use windows::core::HSTRING;

    let handler =
        CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |status, response| {
            done(status.is_ok().then_some(response));
            Ok(())
        }));
    let _ = unsafe {
        core.CallDevToolsProtocolMethod(
            &HSTRING::from(method),
            &HSTRING::from(parameters),
            &handler,
        )
    };
}

/// Runs in the page's main frame, in the world named `world`: the page can
/// neither read nor replace what is there. `parameters` makes the evaluation
/// for the world's context. `done` gets the answer, or none when there is no
/// such world to be had.
#[cfg(target_os = "windows")]
pub(crate) fn evaluate_in(
    core: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2,
    world: &'static str,
    parameters: impl FnOnce(i64) -> String + 'static,
    done: impl FnOnce(Option<String>) + 'static,
) {
    let next = core.clone();
    call(core, "Page.getFrameTree", "{}", move |tree| {
        let Some(frame) = tree.as_deref().and_then(main_frame) else {
            return done(None);
        };
        let made = serde_json::json!({ "frameId": frame, "worldName": world }).to_string();
        let last = next.clone();
        call(&next, "Page.createIsolatedWorld", &made, move |made| {
            let Some(context) = made.as_deref().and_then(context) else {
                return done(None);
            };
            call(&last, "Runtime.evaluate", &parameters(context), done);
        });
    });
}

/// The main frame in a `Page.getFrameTree` answer.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn main_frame(answer: &str) -> Option<String> {
    let answer: serde_json::Value = serde_json::from_str(answer).ok()?;
    answer
        .pointer("/frameTree/frame/id")?
        .as_str()
        .filter(|id| !id.is_empty() && id.len() <= 256)
        .map(str::to_owned)
}

/// The world's context in a `Page.createIsolatedWorld` answer. Asking again
/// for a world the document has answers with the one it has.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn context(answer: &str) -> Option<i64> {
    let answer: serde_json::Value = serde_json::from_str(answer).ok()?;
    answer
        .get("executionContextId")?
        .as_i64()
        .filter(|id| *id > 0)
}

/// The text an evaluation came to; none when it threw or was no text.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn word(answer: &str) -> Option<String> {
    let answer: serde_json::Value = serde_json::from_str(answer).ok()?;
    if answer.get("exceptionDetails").is_some() {
        return None;
    }
    answer.pointer("/result/value")?.as_str().map(str::to_owned)
}

#[cfg(target_os = "windows")]
pub(crate) fn send(view: &wry::WebView, method: &str, parameters: &str) {
    use webview2_com::CallDevToolsProtocolMethodCompletedHandler;
    use windows::core::HSTRING;
    use wry::WebViewExtWindows;

    let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(())));
    // A view that is closing keeps what it had: there is nothing to show.
    let _ = unsafe {
        view.webview().CallDevToolsProtocolMethod(
            &HSTRING::from(method),
            &HSTRING::from(parameters),
            &handler,
        )
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_and_a_world_are_read_from_their_answers_or_not_at_all() {
        assert_eq!(
            main_frame(r#"{"frameTree":{"frame":{"id":"A1"},"childFrames":[]}}"#).as_deref(),
            Some("A1")
        );
        for refused in [
            "",
            "{}",
            r#"{"frameTree":{"frame":{"id":""}}}"#,
            r#"{"frameTree":{"frame":{"id":3}}}"#,
        ] {
            assert_eq!(main_frame(refused), None, "{refused}");
        }
        assert_eq!(context(r#"{"executionContextId":12}"#), Some(12));
        for refused in ["", "{}", r#"{"executionContextId":0}"#] {
            assert_eq!(context(refused), None, "{refused}");
        }
    }

    #[test]
    fn a_word_is_the_text_an_evaluation_came_to() {
        assert_eq!(
            word(r#"{"result":{"type":"string","value":"open"}}"#).as_deref(),
            Some("open")
        );
        for refused in [
            "not json",
            r#"{"result":{"type":"number","value":4}}"#,
            r#"{"result":{"value":"open"},"exceptionDetails":{"text":"x"}}"#,
        ] {
            assert_eq!(word(refused), None, "{refused}");
        }
    }
}
