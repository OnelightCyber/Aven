//! Reader mode in the page itself. Each request is one evaluation in a world
//! of the page's that belongs to Aven, asked through the view's DevTools
//! channel; its answer is one word. The article never leaves the page, and
//! the page can neither read nor replace the scripts.

use aven_core::reader_mode::{Action, Look, State};

/// The world the scripts and the open reader live in.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) const WORLD: &str = "aven-reader";

/// Longest an evaluation runs before the browser ends it, in milliseconds.
/// The page is held still meanwhile, and nothing is shown until the article
/// is whole, so one that is ended leaves the page as it was.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
const MAX_RUN_MS: u32 = 4_000;

/// The longest a word shown in the page is.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
const MAX_WORD_CHARS: usize = 80;

const READABILITY: &str = include_str!("../../../vendor/readability/Readability.js");
const READERABLE: &str = include_str!("../../../vendor/readability/Readability-readerable.js");
const READER: &str = include_str!("platform/reader_mode.js");

/// Whether the reader's side is in this world. Asked of the world's own
/// names: an element the page calls `avenReader` is not one.
const PRESENT: &str = r#"Object.hasOwn(globalThis, "avenReader")"#;

/// The look as the page's side takes it: two numbers and a name that
/// [`Look::read`] chose.
fn look_of(look: Look) -> serde_json::Value {
    serde_json::json!({ "size": look.text_size, "width": look.width, "theme": look.theme })
}

/// Whether the page looks like an article, in one word. `module` is shadowed
/// because the page could have an element of that name.
fn looks_like_one() -> String {
    format!(
        "((module) => {{ {READERABLE}\n try {{ return isProbablyReaderable(document) ? \"article\" : \"plain\"; }} \
         catch {{ return \"plain\"; }} }})()"
    )
}

/// What is run for `action`; `close` is the word on the reader's own way out.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn expression(action: Action, look: Look, close: &str) -> String {
    let is_open = format!("{PRESENT} && avenReader.isOpen()");
    match action {
        // An article shown before the look changed, in a page that slept
        // through it, takes it as the person comes back.
        Action::State => format!(
            "({is_open}) ? (avenReader.wear({}), \"open\") : {}",
            look_of(look),
            looks_like_one()
        ),
        Action::Close => format!("(({is_open}) && avenReader.close(), {})", looks_like_one()),
        Action::Toggle => {
            let look = look_of(look);
            let words = serde_json::json!({
                "close": close.chars().take(MAX_WORD_CHARS).collect::<String>()
            });
            format!(
                "((module) => {{ if ({is_open}) {{ avenReader.close(); return \"article\"; }}\n\
                 if (!({PRESENT})) {{ {READABILITY}\n{READER}\n }}\n\
                 try {{ return avenReader.open({look}, {words}); }} catch {{ return \"nothing\"; }} }})()"
            )
        }
    }
}

/// What restyles the article a page shows, if it shows one.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn restyling(look: Look) -> String {
    format!("{PRESENT} && void avenReader.wear({})", look_of(look))
}

/// The article an open reader shows, or nothing: what reading aloud reads
/// before the page's own text.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn shown_text() -> String {
    format!("({PRESENT} ? avenReader.text() : \"\")")
}

/// What `Runtime.evaluate` is sent to run `expression` in the world
/// `context`. Showing the article is the person's own click on Aven's
/// control; the page gets no gesture to spend.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn parameters(expression: &str, context: i64) -> String {
    serde_json::json!({
        "expression": expression,
        "contextId": context,
        "returnByValue": true,
        "awaitPromise": false,
        "userGesture": false,
        "includeCommandLineAPI": false,
        "timeout": MAX_RUN_MS,
    })
    .to_string()
}

/// The state in the evaluation's answer; one that threw, was ended, or
/// answered anything but one of the expected words, is no answer.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn state_of(answer: Option<&str>) -> State {
    answer
        .and_then(crate::devtools::word)
        .map_or(State::Unavailable, |word| State::from_page(&word))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::Digest as _;

    fn toggle(look: Look, close: &str) -> String {
        expression(Action::Toggle, look, close)
    }

    #[test]
    fn the_vendored_scripts_are_the_release_unmodified() {
        let record = include_str!("../../../vendor/readability/FORK.toml");
        for (name, text) in [
            (
                "LICENSE.md",
                include_str!("../../../vendor/readability/LICENSE.md"),
            ),
            ("Readability.js", READABILITY),
            ("Readability-readerable.js", READERABLE),
        ] {
            let digest: String = sha2::Sha256::digest(text.as_bytes())
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            assert!(
                record.contains(&format!("\"{name}\" = \"{digest}\"")),
                "{name} is not the file FORK.toml records"
            );
        }
    }

    #[test]
    fn the_readers_own_script_parses_no_markup_and_talks_to_nobody() {
        assert!(READER.len() < 24 * 1024);
        for reach in [
            "innerHTML",
            "outerHTML",
            "insertAdjacentHTML",
            "document.write",
            "DOMParser",
            "createContextualFragment",
            "setHTMLUnsafe",
            "fetch(",
            "XMLHttpRequest",
            "WebSocket",
            "sendBeacon",
            "postMessage",
            "eval(",
            "Function(",
            "localStorage",
            "document.cookie",
            "import(",
        ] {
            assert!(!READER.contains(reach), "the script must not use {reach}");
        }
        assert!(READER.contains(r#"attachShadow({ mode: "closed" })"#));
    }

    #[test]
    fn readability_never_reaches_the_places_that_write_markup() {
        // Where the release writes markup back: a noscript's image, and a
        // look that starts over. If a newer one adds a place, look again.
        assert_eq!(READABILITY.matches(".innerHTML = ").count(), 2);
        assert!(READABILITY.contains("tmp.innerHTML = noscript.innerHTML;"));
        assert!(READABILITY.contains("if (textLength < this._charThreshold)"));
        assert!(READER.contains(r#"copy.querySelectorAll("noscript")"#));
        assert!(READER.contains("charThreshold: -1,"));
        for flag in [
            "FLAG_STRIP_UNLIKELYS: 0x1",
            "FLAG_WEIGHT_CLASSES: 0x2",
            "FLAG_CLEAN_CONDITIONALLY: 0x4",
        ] {
            assert!(READABILITY.contains(flag), "{flag}");
        }
        assert!(READER.contains("[7, 6, 4, 0]"));
    }

    #[test]
    fn the_look_and_the_word_go_in_as_data() {
        let script = toggle(
            Look {
                text_size: 24,
                width: 86,
                theme: "sepia",
            },
            "Close \"); alert(1); (\"",
        );
        assert!(script.contains(r#"{"size":24,"theme":"sepia","width":86}"#));
        assert!(script.contains(r#"{"close":"Close \"); alert(1); (\""}"#));
        let long = toggle(Look::default(), &"x".repeat(5_000));
        assert!(!long.contains(&"x".repeat(MAX_WORD_CHARS + 1)));
        assert!(restyling(Look::default()).contains(r#"{"size":19,"theme":"auto","width":66}"#));
    }

    #[test]
    fn asking_where_the_reader_is_never_opens_it_nor_carries_the_whole_script() {
        for action in [Action::State, Action::Close] {
            let script = expression(action, Look::default(), "Close");
            assert!(!script.contains("avenReader.open("));
            assert!(script.len() < 8 * 1024, "{action:?} sends {}", script.len());
        }
        assert!(expression(Action::Close, Look::default(), "").contains("avenReader.close()"));
        assert!(!expression(Action::State, Look::default(), "").contains("avenReader.close()"));
    }

    #[test]
    fn an_evaluation_stays_in_its_world_and_is_ended_in_time() {
        let sent: serde_json::Value = serde_json::from_str(&parameters("1", 7)).expect("json");
        assert_eq!(sent["contextId"], 7);
        assert_eq!(sent["timeout"], MAX_RUN_MS);
        assert_eq!(sent["userGesture"], false);
        assert_eq!(sent["returnByValue"], true);
        assert_eq!(sent["includeCommandLineAPI"], false);
    }

    #[test]
    fn the_answer_is_one_word_or_nothing() {
        assert_eq!(
            state_of(Some(r#"{"result":{"type":"string","value":"open"}}"#)),
            State::Open
        );
        assert_eq!(
            state_of(Some(r#"{"result":{"type":"string","value":"too-large"}}"#)),
            State::TooLarge
        );
        for refused in [
            Some(r#"{"result":{"type":"object"},"exceptionDetails":{"text":"x"}}"#),
            Some(r#"{"result":{"type":"string","value":"open sesame"}}"#),
            Some("not json"),
            None,
        ] {
            assert_eq!(state_of(refused), State::Unavailable);
        }
    }
}
