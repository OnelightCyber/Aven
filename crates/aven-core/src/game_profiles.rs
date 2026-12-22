//! Game mode profiles: what game mode does, game by game. A game is known by
//! its program's file name, as Windows reports the window in front; game
//! mode notes the games it sees so the person can give each its own profile.
//! Both lists stay on the PC.

/// The profiles, as JSON: `[{"exe":"game.exe","mode":"pages","network":"5"}]`.
/// What a profile leaves out is what game mode does for every game.
pub const PROFILES_SETTING: &str = "performance.game-profiles";
/// The games game mode saw, most recent first, as a JSON list of file names.
pub const SEEN_SETTING: &str = "performance.games-seen";

pub const MAX_PROFILES: usize = 32;
pub const MAX_SEEN: usize = 16;
const MAX_EXE_CHARS: usize = 64;

/// The network limits offered, in megabits per second for each page; 0 is none.
pub const NETWORK_CAPS: [&str; 7] = ["0", "1", "2", "5", "10", "25", "50"];

/// What game mode does while one game is in front.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// As for every game: hidden pages sleep and Aven slows down.
    #[default]
    Usual,
    /// This program is no game: game mode does not start for it.
    Ignore,
    /// Hidden pages stay awake; Aven still slows down.
    KeepPages,
    /// Hidden pages stay awake and Aven runs at full speed.
    FullSpeed,
}

/// One game's profile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameProfile {
    pub exe: String,
    pub mode: Mode,
    /// The network limit while it is in front; `None` is the usual one.
    pub network_megabits: Option<u32>,
}

/// What game mode does while a game is in front, once its profile is read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Effects {
    /// Whether game mode is on at all for it.
    pub active: bool,
    pub sleep_pages: bool,
    pub slow_down: bool,
    /// Whether the downloads under way wait for it: not at full speed.
    pub pause_downloads: bool,
    /// Whether notifications wait for it: they cover any game alike.
    pub hold_notifications: bool,
    /// The network limit in its place; `None` keeps the usual one.
    pub network_megabits: Option<u32>,
}

/// What game mode does for a game with `profile`, or with none.
pub fn effects(profile: Option<&GameProfile>) -> Effects {
    let mode = profile.map_or(Mode::Usual, |profile| profile.mode);
    Effects {
        active: mode != Mode::Ignore,
        sleep_pages: mode == Mode::Usual,
        slow_down: matches!(mode, Mode::Usual | Mode::KeepPages),
        pause_downloads: matches!(mode, Mode::Usual | Mode::KeepPages),
        hold_notifications: mode != Mode::Ignore,
        network_megabits: profile
            .filter(|_| mode != Mode::Ignore)
            .and_then(|profile| profile.network_megabits),
    }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Stored {
    exe: String,
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    network: Option<String>,
}

/// Whether `exe` is a program file name as game mode notes it: lowercase,
/// a name of its own, ending in `.exe`.
pub fn exe_allowed(exe: &str) -> bool {
    exe.len() > ".exe".len()
        && exe.len() <= MAX_EXE_CHARS
        && exe.ends_with(".exe")
        && exe.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"._- ".contains(&byte)
        })
}

/// The program file name in a full Windows path, as game mode notes it.
pub fn exe_name(path: &str) -> Option<String> {
    let name = path.rsplit(['\\', '/']).next()?.to_ascii_lowercase();
    exe_allowed(&name).then_some(name)
}

/// The profiles in a stored value; `None` for anything malformed, a value
/// not offered, a name twice or too many. An empty value is no profile.
pub fn parse_profiles(value: &str) -> Option<Vec<GameProfile>> {
    if value.is_empty() {
        return Some(Vec::new());
    }
    let stored: Vec<Stored> = serde_json::from_str(value).ok()?;
    if stored.len() > MAX_PROFILES {
        return None;
    }
    let mut profiles: Vec<GameProfile> = Vec::with_capacity(stored.len());
    for entry in stored {
        if !exe_allowed(&entry.exe) || profiles.iter().any(|profile| profile.exe == entry.exe) {
            return None;
        }
        let mode = match entry.mode.as_deref() {
            None => Mode::Usual,
            Some("ignore") => Mode::Ignore,
            Some("pages") => Mode::KeepPages,
            Some("full") => Mode::FullSpeed,
            Some(_) => return None,
        };
        let network_megabits = match entry.network {
            None => None,
            Some(value) if NETWORK_CAPS.contains(&value.as_str()) => value.parse().ok(),
            Some(_) => return None,
        };
        profiles.push(GameProfile {
            exe: entry.exe,
            mode,
            network_megabits,
        });
    }
    Some(profiles)
}

/// The games seen in a stored value; `None` for anything malformed.
pub fn parse_seen(value: &str) -> Option<Vec<String>> {
    if value.is_empty() {
        return Some(Vec::new());
    }
    let seen: Vec<String> = serde_json::from_str(value).ok()?;
    let unique = seen
        .iter()
        .enumerate()
        .all(|(index, exe)| !seen[..index].contains(exe));
    (seen.len() <= MAX_SEEN && unique && seen.iter().all(|exe| exe_allowed(exe))).then_some(seen)
}

/// The games seen once `exe` was seen again: first, once, the oldest let go.
pub fn seen_with(seen: &[String], exe: &str) -> Vec<String> {
    std::iter::once(exe.to_owned())
        .chain(seen.iter().filter(|known| *known != exe).cloned())
        .take(MAX_SEEN)
        .collect()
}

/// The stored form of a list of games seen.
pub fn seen_value(seen: &[String]) -> String {
    serde_json::to_string(seen).unwrap_or_else(|_| "[]".to_owned())
}

/// `exe`'s profile, if the person gave it one.
pub fn find<'a>(profiles: &'a [GameProfile], exe: &str) -> Option<&'a GameProfile> {
    profiles.iter().find(|profile| profile.exe == exe)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_profile_holds_a_mode_and_a_network_limit_and_leaves_out_the_rest() {
        let profiles = parse_profiles(
            r#"[{"exe":"robloxplayerbeta.exe","mode":"pages","network":"5"},{"exe":"obs64.exe","mode":"ignore"},{"exe":"cs2.exe","network":"0"}]"#,
        )
        .expect("valid");
        assert_eq!(
            profiles[0],
            GameProfile {
                exe: "robloxplayerbeta.exe".into(),
                mode: Mode::KeepPages,
                network_megabits: Some(5),
            }
        );
        assert_eq!(
            find(&profiles, "obs64.exe").map(|p| p.mode),
            Some(Mode::Ignore)
        );
        assert_eq!(
            find(&profiles, "cs2.exe").and_then(|p| p.network_megabits),
            Some(0)
        );
        assert_eq!(find(&profiles, "other.exe"), None);
        assert_eq!(parse_profiles(""), Some(Vec::new()));
    }

    #[test]
    fn what_game_mode_does_follows_the_profile() {
        let usual = effects(None);
        assert_eq!(
            usual,
            Effects {
                active: true,
                sleep_pages: true,
                slow_down: true,
                pause_downloads: true,
                hold_notifications: true,
                network_megabits: None
            }
        );
        let profile = |mode, network| GameProfile {
            exe: "game.exe".into(),
            mode,
            network_megabits: network,
        };
        let ignored = effects(Some(&profile(Mode::Ignore, Some(5))));
        assert!(!ignored.active);
        assert!(
            !ignored.pause_downloads && !ignored.hold_notifications,
            "a program that is no game holds nothing back"
        );
        assert_eq!(
            ignored.network_megabits, None,
            "an ignored program limits nothing"
        );
        let pages = effects(Some(&profile(Mode::KeepPages, None)));
        assert!(pages.active && !pages.sleep_pages && pages.slow_down);
        assert!(pages.pause_downloads && pages.hold_notifications);
        let full = effects(Some(&profile(Mode::FullSpeed, Some(0))));
        assert!(full.active && !full.sleep_pages && !full.slow_down);
        assert!(
            !full.pause_downloads && full.hold_notifications,
            "at full speed downloads go on; the game is still not covered"
        );
        assert_eq!(
            full.network_megabits,
            Some(0),
            "no limit at all for this one"
        );
    }

    #[test]
    fn anything_not_offered_or_malformed_is_refused_whole() {
        for value in [
            r#"[{"exe":"game.exe","mode":"turbo"}]"#,
            r#"[{"exe":"game.exe","network":"1000"}]"#,
            r#"[{"exe":"Game.exe"}]"#,
            r#"[{"exe":"..\\evil.exe"}]"#,
            r#"[{"exe":"game.bat"}]"#,
            r#"[{"exe":"game.exe"},{"exe":"game.exe"}]"#,
            r#"[{"exe":"game.exe","extra":"1"}]"#,
            r#"{"exe":"game.exe"}"#,
            "not json",
        ] {
            assert_eq!(parse_profiles(value), None, "{value}");
        }
        let many = format!(
            "[{}]",
            (0..=MAX_PROFILES)
                .map(|n| format!(r#"{{"exe":"game{n}.exe"}}"#))
                .collect::<Vec<_>>()
                .join(",")
        );
        assert_eq!(parse_profiles(&many), None);
    }

    #[test]
    fn a_game_is_known_by_its_program_file_name() {
        assert_eq!(
            exe_name(r"C:\Program Files (x86)\Roblox\Versions\v1\RobloxPlayerBeta.exe"),
            Some("robloxplayerbeta.exe".into())
        );
        assert_eq!(
            exe_name("D:/Games/Celeste/Celeste.exe"),
            Some("celeste.exe".into())
        );
        assert_eq!(exe_name(r"C:\tools\script.ps1"), None);
        assert_eq!(exe_name(r"C:\x\éé.exe"), None, "only plain names are noted");
        assert_eq!(exe_name(&format!(r"C:\{}.exe", "a".repeat(80))), None);
    }

    #[test]
    fn the_games_seen_keep_the_latest_first_once_each_and_a_bounded_few() {
        let seen = seen_with(&[], "a.exe");
        let seen = seen_with(&seen, "b.exe");
        let seen = seen_with(&seen, "a.exe");
        assert_eq!(seen, ["a.exe", "b.exe"]);
        let mut many = Vec::new();
        for n in 0..(MAX_SEEN + 4) {
            many = seen_with(&many, &format!("game{n}.exe"));
        }
        assert_eq!(many.len(), MAX_SEEN);
        assert_eq!(many[0], format!("game{}.exe", MAX_SEEN + 3));
        assert_eq!(parse_seen(&seen_value(&many)), Some(many));
        assert_eq!(parse_seen(r#"["a.exe","a.exe"]"#), None);
        assert_eq!(parse_seen(r#"["A.EXE"]"#), None);
        assert_eq!(parse_seen(""), Some(Vec::new()));
    }
}
