//! Read aloud in the page itself. Each request is one evaluation in the
//! page, asked through the view's DevTools channel; its answer is one word.
//! The page's text never leaves it: it is read there, by the browser's own
//! speech, with a voice installed on the PC. Voices that would send the text
//! to a service (Windows' online voices) are never used.

use aven_core::read_aloud::{Action, State};

/// Longest text read, in characters: a long article, never a whole archive.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
const MAX_CHARS: usize = 100_000;

/// What the reading's state is, said in one word, after `step` ran.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn control(step: &str) -> String {
    format!(
        "(() => {{ const speech = globalThis.speechSynthesis; if (!speech) return \"unavailable\"; {step} \
         const busy = speech.speaking || speech.pending; \
         return busy && speech.paused ? \"paused\" : busy ? \"speaking\" : \"idle\"; }})()"
    )
}

/// The page's text, read from its start with a local voice in the page's
/// language, sentence by sentence. With the reader open that text is the
/// article it shows, which only the reader's own world can see.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn start(rate_percent: u16) -> String {
    let rate = f32::from(rate_percent.clamp(50, 200)) / 100.0;
    let shown = crate::reader_mode::shown_text();
    format!(
        r#"(async () => {{
  const speech = globalThis.speechSynthesis;
  if (!speech || typeof SpeechSynthesisUtterance !== "function") return "unavailable";
  speech.cancel();
  const root = document.querySelector("article") || document.querySelector("main, [role=main]") || document.body;
  const text = ({shown} || (root && root.innerText) || "").replace(/\s+/g, " ").trim().slice(0, {MAX_CHARS});
  if (!text) return "no-text";
  let voices = speech.getVoices();
  if (!voices.length) {{
    await new Promise((done) => {{
      speech.addEventListener("voiceschanged", done, {{ once: true }});
      setTimeout(done, 1500);
    }});
    voices = speech.getVoices();
  }}
  const local = voices.filter((voice) => voice.localService);
  const lang = (document.documentElement.lang || navigator.language || "").toLowerCase();
  const base = lang.split("-")[0];
  const voice =
    local.find((candidate) => candidate.lang.toLowerCase() === lang) ||
    local.find((candidate) => candidate.lang.toLowerCase().split("-")[0] === base) ||
    local.find((candidate) => candidate.default) ||
    local[0];
  if (!voice) return "no-voice";
  const say = (words) => {{
    const utterance = new SpeechSynthesisUtterance(words);
    utterance.voice = voice;
    utterance.lang = voice.lang;
    utterance.rate = {rate};
    speech.speak(utterance);
  }};
  let chunk = "";
  for (const piece of text.match(/[^.!?。！？]+[.!?。！？]*\s*/g) || [text]) {{
    if (chunk && chunk.length + piece.length > 240) {{
      say(chunk);
      chunk = "";
    }}
    chunk += piece;
  }}
  if (chunk) say(chunk);
  return "speaking";
}})()"#
    )
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn expression(action: Action) -> String {
    match action {
        Action::Start { rate_percent } => start(rate_percent),
        Action::Pause => control("speech.pause();"),
        Action::Resume => control("speech.resume();"),
        Action::Stop => control("speech.cancel();"),
        Action::State => control(""),
    }
}

/// What `Runtime.evaluate` is sent. Starting speech needs a gesture, which
/// the person's click on Aven's control is; the page gets none to spend.
/// A `context` is the world to run in; without one it is the page's own.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn parameters(action: Action, context: Option<i64>) -> String {
    let mut sent = serde_json::json!({
        "expression": expression(action),
        "returnByValue": true,
        "awaitPromise": true,
        "userGesture": matches!(action, Action::Start { .. } | Action::Resume),
        "includeCommandLineAPI": false,
    });
    if let Some(context) = context {
        sent["contextId"] = context.into();
    }
    sent.to_string()
}

/// The state in the evaluation's answer; a page that threw, or answered
/// anything but one of the expected words, could not be asked.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn state_of(answer: Option<&str>) -> State {
    answer
        .and_then(crate::devtools::word)
        .map_or(State::Unavailable, |word| State::from_page(&word))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_voices_kept_on_the_pc_read_and_nothing_talks_to_the_network() {
        let script = start(100);
        assert!(script.contains("voice.localService"));
        for reach in [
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
            assert!(!script.contains(reach), "{reach}");
        }
        assert!(script.contains(&format!(".slice(0, {MAX_CHARS})")));
    }

    #[test]
    fn the_speed_goes_in_as_a_number_within_bounds() {
        assert!(start(125).contains("utterance.rate = 1.25;"));
        assert!(start(10).contains("utterance.rate = 0.5;"));
        assert!(start(1000).contains("utterance.rate = 2;"));
    }

    #[test]
    fn each_request_is_one_evaluation_and_only_a_start_or_resume_carries_a_gesture() {
        for (action, gesture) in [
            (Action::Start { rate_percent: 100 }, true),
            (Action::Resume, true),
            (Action::Pause, false),
            (Action::Stop, false),
            (Action::State, false),
        ] {
            let sent: serde_json::Value =
                serde_json::from_str(&parameters(action, None)).expect("json");
            assert_eq!(sent["userGesture"], gesture, "{action:?}");
            assert_eq!(sent["returnByValue"], true);
            assert_eq!(sent["includeCommandLineAPI"], false);
            assert!(sent.get("contextId").is_none());
        }
        assert!(expression(Action::Stop).contains("speech.cancel();"));
        assert!(expression(Action::Pause).contains("speech.pause();"));
    }

    #[test]
    fn an_open_reader_is_read_before_the_page_and_from_its_own_world() {
        let action = Action::Start { rate_percent: 100 };
        let sent: serde_json::Value =
            serde_json::from_str(&parameters(action, Some(9))).expect("json");
        assert_eq!(sent["contextId"], 9);
        let script = start(100);
        let shown = script.find("avenReader.text()").expect("the article");
        let page = script.find("root.innerText").expect("the page's text");
        assert!(shown < page);
    }

    #[test]
    fn the_answer_is_one_word_or_nothing() {
        assert_eq!(
            state_of(Some(r#"{"result":{"type":"string","value":"speaking"}}"#)),
            State::Speaking
        );
        assert_eq!(
            state_of(Some(r#"{"result":{"type":"string","value":"no-voice"}}"#)),
            State::NoVoice
        );
        assert_eq!(
            state_of(Some(
                r#"{"result":{"type":"object"},"exceptionDetails":{"text":"x"}}"#
            )),
            State::Unavailable
        );
        assert_eq!(state_of(Some("not json")), State::Unavailable);
        assert_eq!(state_of(None), State::Unavailable);
    }
}
