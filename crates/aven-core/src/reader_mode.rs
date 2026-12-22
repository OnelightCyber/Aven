//! Reader mode: the article of the page in front, shown alone and over the
//! page, in the page itself. Its text never comes into Aven's interface: the
//! page's side answers in one word, and takes a look made of numbers and
//! names chosen here.

/// The settings that hold the person's look.
pub const TEXT_SIZE_SETTING: &str = "reader.text-size";
pub const WIDTH_SETTING: &str = "reader.width";
pub const THEME_SETTING: &str = "reader.theme";

/// The text sizes offered, in pixels.
pub const TEXT_SIZES: [&str; 7] = ["15", "17", "19", "21", "24", "28", "32"];
const DEFAULT_TEXT_SIZE: u16 = 19;

/// The column widths offered, by name, and how many characters each holds.
pub const WIDTHS: [(&str, u16); 3] = [("narrow", 52), ("medium", 66), ("wide", 86)];
const DEFAULT_WIDTH: u16 = 66;

/// The colours offered: the system's light or dark, or one of its own.
pub const THEMES: [&str; 4] = ["auto", "light", "sepia", "dark"];

/// How the article is set, from the person's settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    pub text_size: u16,
    /// The column, in characters.
    pub width: u16,
    pub theme: &'static str,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            text_size: DEFAULT_TEXT_SIZE,
            width: DEFAULT_WIDTH,
            theme: THEMES[0],
        }
    }
}

impl Look {
    /// The look the settings hold. A value that is not one offered is the
    /// ordinary one, so nothing else ever reaches a page.
    pub fn read(setting: impl Fn(&str) -> Option<String>) -> Self {
        let ordinary = Self::default();
        let text_size = setting(TEXT_SIZE_SETTING)
            .filter(|value| TEXT_SIZES.contains(&value.as_str()))
            .and_then(|value| value.parse().ok())
            .unwrap_or(ordinary.text_size);
        let width = setting(WIDTH_SETTING)
            .and_then(|value| WIDTHS.iter().find(|(name, _)| *name == value))
            .map_or(ordinary.width, |(_, characters)| *characters);
        let theme = setting(THEME_SETTING)
            .and_then(|value| THEMES.into_iter().find(|name| *name == value))
            .unwrap_or(ordinary.theme);
        Self {
            text_size,
            width,
            theme,
        }
    }

    /// Whether a setting is part of the look.
    pub fn is_made_of(key: &str) -> bool {
        matches!(key, TEXT_SIZE_SETTING | WIDTH_SETTING | THEME_SETTING)
    }
}

/// Whether a value may be stored for one of the look's settings.
pub fn admits(key: &str, value: &str) -> bool {
    match key {
        TEXT_SIZE_SETTING => TEXT_SIZES.contains(&value),
        WIDTH_SETTING => WIDTHS.iter().any(|(name, _)| *name == value),
        THEME_SETTING => THEMES.contains(&value),
        _ => false,
    }
}

/// What the person asks of the page in front.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Show the article, or leave it when it is shown.
    Toggle,
    Close,
    /// Only say whether it is shown, or looks like one.
    State,
}

/// Where the reader is, as the page answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// The article is shown over the page.
    Open,
    /// The page looks like an article.
    Article,
    /// The page does not look like one; asking may still find one.
    Plain,
    /// The person asked, and nothing readable was found.
    Nothing,
    /// The page holds more than is worked through.
    TooLarge,
    /// No page in front, or it could not be asked.
    Unavailable,
}

impl State {
    /// The page's one-word answer; anything else is no answer at all.
    pub fn from_page(answer: &str) -> Self {
        match answer {
            "open" => Self::Open,
            "article" => Self::Article,
            "plain" => Self::Plain,
            "nothing" => Self::Nothing,
            "too-large" => Self::TooLarge,
            _ => Self::Unavailable,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(pairs: &[(&str, &str)]) -> Look {
        let pairs: std::collections::HashMap<String, String> = pairs
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect();
        Look::read(|key| pairs.get(key).cloned())
    }

    #[test]
    fn the_look_is_the_persons_or_the_ordinary_one() {
        assert_eq!(look(&[]), Look::default());
        assert_eq!(
            look(&[
                (TEXT_SIZE_SETTING, "24"),
                (WIDTH_SETTING, "wide"),
                (THEME_SETTING, "sepia"),
            ]),
            Look {
                text_size: 24,
                width: 86,
                theme: "sepia",
            }
        );
        // Whatever a store was made to hold, a page gets a value offered.
        assert_eq!(
            look(&[
                (TEXT_SIZE_SETTING, "900"),
                (WIDTH_SETTING, "66"),
                (THEME_SETTING, "\");alert(1);(\""),
            ]),
            Look::default()
        );
    }

    #[test]
    fn only_what_is_offered_may_be_stored() {
        for (key, good, bad) in [
            (TEXT_SIZE_SETTING, "15", "16"),
            (WIDTH_SETTING, "narrow", "52"),
            (THEME_SETTING, "auto", "black"),
        ] {
            assert!(admits(key, good), "{key}");
            assert!(!admits(key, bad), "{key}");
            assert!(!admits(key, ""), "{key}");
            assert!(Look::is_made_of(key));
        }
        assert!(!admits("reader.font", "15"));
        assert!(!Look::is_made_of("ui.theme"));
        assert!(TEXT_SIZES.contains(&DEFAULT_TEXT_SIZE.to_string().as_str()));
        assert!(WIDTHS.iter().any(|(_, width)| *width == DEFAULT_WIDTH));
    }

    #[test]
    fn the_page_answers_in_one_word_and_anything_else_is_no_answer() {
        for (word, state) in [
            ("open", State::Open),
            ("article", State::Article),
            ("plain", State::Plain),
            ("nothing", State::Nothing),
            ("too-large", State::TooLarge),
            ("Open", State::Unavailable),
            ("<b>open</b>", State::Unavailable),
            ("", State::Unavailable),
        ] {
            assert_eq!(State::from_page(word), state, "{word}");
        }
    }
}
