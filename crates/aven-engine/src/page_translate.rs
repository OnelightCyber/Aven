//! A page shown in another language, once the person asks for it.
//!
//! The script runs in Aven's own world of the page's main document. It hands
//! out the texts near what is on screen in small lots, and shows what comes
//! back in their place as text, never as markup. What a page says is data:
//! a lot is bounded here again, and a page can neither ask for one nor tell
//! that it is being translated otherwise than by reading its own words.

/// Texts in one lot at most, and the longest of them.
const MAX_TEXTS: usize = 60;
const MAX_TEXT_CHARS: usize = 4_000;

/// What is asked of the page a tab shows. The token names one translation:
/// a document that has not begun it answers nothing.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PageTranslateCall {
    /// Begins, and says how many texts there are. A page of another site
    /// than the one the person agreed to answers nothing.
    Start {
        /// The translation's own number.
        token: u64,
        /// The site the page has to be of still.
        origin: String,
    },
    /// The next lot. It is answered once there is something to translate,
    /// which can be when the person scrolls, much later. Asked again of a
    /// page that has had its share, it is only answered once that page goes.
    Next {
        /// The translation's own number.
        token: u64,
    },
    /// Shows what the texts of a lot became.
    Put {
        /// The translation's own number.
        token: u64,
        /// The lot's number.
        lot: u64,
        /// One entry a text, none where it stays as it was.
        texts: Vec<Option<String>>,
    },
    /// Gives the page its own words back.
    Stop,
}

/// Some of a page's texts, in reading order.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PageLot {
    /// Texts to translate.
    Texts {
        /// Names the lot when its answers are shown.
        lot: u64,
        /// The texts, one line each.
        texts: Vec<String>,
    },
    /// The page has had its share: no more lots will come.
    Full,
}

/// What an answer to [`PageTranslateCall::Next`] holds; none when the page
/// moved on, or when it is not a lot.
pub fn lot_of(answer: Option<serde_json::Value>) -> Option<PageLot> {
    let serde_json::Value::Object(mut answer) = answer? else {
        return None;
    };
    let lot = answer.get("id")?.as_u64()?;
    if lot == 0 {
        return Some(PageLot::Full);
    }
    let serde_json::Value::Array(texts) = answer.remove("texts")? else {
        return None;
    };
    if texts.is_empty() || texts.len() > MAX_TEXTS {
        return None;
    }
    let texts = texts
        .into_iter()
        .map(|text| match text {
            serde_json::Value::String(text) if text.chars().count() <= MAX_TEXT_CHARS => Some(text),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    Some(PageLot::Texts { lot, texts })
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
const SOURCE: &str = include_str!("platform/page_translate.js");

/// The expression that carries out `call`. Everything given is written as
/// JSON: data to the script, never part of it.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn expression(call: &PageTranslateCall) -> Option<String> {
    let ask = |method: &str, arguments: String| {
        format!("globalThis.__avenTranslate?.{method}({arguments}) ?? null")
    };
    Some(match call {
        PageTranslateCall::Start { token, origin } => {
            let origin = serde_json::to_string(origin).ok()?;
            let begin = ask("start", format!("\"{token}\",{origin}"));
            format!("{SOURCE}\n;{begin}")
        }
        PageTranslateCall::Next { token } => ask("next", format!("\"{token}\"")),
        PageTranslateCall::Put { token, lot, texts } => {
            let texts = serde_json::to_string(texts).ok()?;
            ask("put", format!("\"{token}\",{lot},{texts}"))
        }
        PageTranslateCall::Stop => ask("stop", String::new()),
    })
}

/// Carries out `call` in the main document `core` shows now.
#[cfg(target_os = "windows")]
pub(crate) fn ask(
    core: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2,
    call: &PageTranslateCall,
    done: impl FnOnce(Option<serde_json::Value>) + 'static,
) {
    let Some(expression) = expression(call) else {
        return done(None);
    };
    let read = |answer: Option<String>, at: &str| {
        let answer: serde_json::Value = serde_json::from_str(&answer?).ok()?;
        answer.pointer(at).cloned()
    };
    let (second, third) = (core.clone(), core.clone());
    crate::devtools::call(core, "Page.getFrameTree", "{}", move |answer| {
        let Some(frame) = read(answer, "/frameTree/frame/id") else {
            return done(None);
        };
        // The same world each time: the browser keeps one of a name.
        let world = serde_json::json!({
            "frameId": frame,
            "worldName": crate::consent::WORLD,
        })
        .to_string();
        crate::devtools::call(&second, "Page.createIsolatedWorld", &world, move |answer| {
            let Some(context) = read(answer, "/executionContextId") else {
                return done(None);
            };
            let program = serde_json::json!({
                "expression": expression,
                "contextId": context,
                "includeCommandLineAPI": false,
                "returnByValue": true,
                "awaitPromise": true,
            })
            .to_string();
            crate::devtools::call(&third, "Runtime.evaluate", &program, move |answer| {
                done(read(answer, "/result/value").filter(|value| !value.is_null()));
            });
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_lot_is_what_the_script_hands_out_and_nothing_larger() {
        assert_eq!(
            lot_of(Some(json!({"id": 3, "texts": ["Hello", "world"]}))),
            Some(PageLot::Texts {
                lot: 3,
                texts: vec!["Hello".into(), "world".into()],
            })
        );
        assert_eq!(
            lot_of(Some(json!({"id": 0, "texts": []}))),
            Some(PageLot::Full)
        );
        let long = "x".repeat(MAX_TEXT_CHARS + 1);
        for refused in [
            json!(null),
            json!([]),
            json!({"id": -1, "texts": ["a"]}),
            json!({"id": 1}),
            json!({"id": 1, "texts": []}),
            json!({"id": 1, "texts": "a"}),
            json!({"id": 1, "texts": ["a", 2]}),
            json!({"id": 1, "texts": [long]}),
            json!({"id": 1, "texts": vec!["a"; MAX_TEXTS + 1]}),
        ] {
            assert_eq!(lot_of(Some(refused.clone())), None, "{refused}");
        }
        assert_eq!(lot_of(None), None);
    }

    #[test]
    fn what_is_shown_is_data_to_the_script() {
        let call = PageTranslateCall::Put {
            token: 7,
            lot: 2,
            texts: vec![Some("\"]);alert(1)//".into()), None],
        };
        assert_eq!(
            expression(&call).as_deref(),
            Some("globalThis.__avenTranslate?.put(\"7\",2,[\"\\\"]);alert(1)//\",null]) ?? null")
        );
        let start = expression(&PageTranslateCall::Start {
            token: 7,
            origin: "https://site.example".into(),
        })
        .expect("a program");
        assert!(start.starts_with("//"));
        assert!(start.ends_with("?.start(\"7\",\"https://site.example\") ?? null"));
    }
}
