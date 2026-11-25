//! Read aloud: the page in front read by a voice installed on the PC. The
//! page's text is read where it is, in the page itself, with a voice Windows
//! keeps on the computer: nothing is sent anywhere, and the text never comes
//! into Aven's own interface.

/// The setting that holds the reading speed.
pub const RATE_SETTING: &str = "read-aloud.rate";

/// The speeds offered, in percent of the voice's own.
pub const RATES: [&str; 4] = ["75", "100", "125", "150"];

/// What the person asks of the reading.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Read the page in front from its start, at this speed.
    Start {
        rate_percent: u16,
    },
    Pause,
    Resume,
    Stop,
    /// Only say where the reading is.
    State,
}

/// Where the reading is, as the page answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Speaking,
    Paused,
    Idle,
    /// The page has no text to read.
    NoText,
    /// The PC has no voice of its own installed.
    NoVoice,
    /// No page in front, or it could not be asked.
    Unavailable,
}

impl State {
    /// The page's one-word answer; anything else is no answer at all.
    pub fn from_page(answer: &str) -> Self {
        match answer {
            "speaking" => Self::Speaking,
            "paused" => Self::Paused,
            "idle" => Self::Idle,
            "no-text" => Self::NoText,
            "no-voice" => Self::NoVoice,
            _ => Self::Unavailable,
        }
    }
}

/// The speed the person chose, or the voice's own when the setting is
/// missing or not one of the speeds offered.
pub fn rate_percent(value: Option<&str>) -> u16 {
    value
        .filter(|value| RATES.contains(value))
        .and_then(|value| value.parse().ok())
        .unwrap_or(100)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_speeds_offered_are_read_and_anything_else_is_the_voices_own() {
        assert_eq!(rate_percent(Some("125")), 125);
        assert_eq!(rate_percent(Some("75")), 75);
        assert_eq!(rate_percent(Some("300")), 100);
        assert_eq!(rate_percent(Some("fast")), 100);
        assert_eq!(rate_percent(None), 100);
    }

    #[test]
    fn the_page_answers_in_one_word_and_anything_else_is_no_answer() {
        assert_eq!(State::from_page("speaking"), State::Speaking);
        assert_eq!(State::from_page("paused"), State::Paused);
        assert_eq!(State::from_page("idle"), State::Idle);
        assert_eq!(State::from_page("no-text"), State::NoText);
        assert_eq!(State::from_page("no-voice"), State::NoVoice);
        assert_eq!(State::from_page("Speaking"), State::Unavailable);
        assert_eq!(State::from_page("<script>"), State::Unavailable);
    }
}
