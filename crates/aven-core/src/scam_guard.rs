//! Pages that hold the person where they are: the "your PC is infected"
//! screens that fill the display, ask the same thing over and over and take
//! Back away.
//!
//! What a page does decides. What it says is read only once it has already
//! done one of those things, and only settles a case that is not clear yet:
//! words alone never count. A view has one guard, told what the browser itself
//! saw, so a page can neither speak to it nor quiet it.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// Whether pages are watched. On until the person turns it off.
pub const SETTING: &str = "privacy.scam-guard";
/// The sites the person trusts, one host a line.
pub const TRUSTED_SETTING: &str = "privacy.scam-guard-except";

/// Dialogs a page opens by itself, one after another, before it is a loop.
/// Two or three in a row are how old forms report what is missing.
const UNASKED_DIALOGS: usize = 4;
const UNASKED_WINDOW: Duration = Duration::from_secs(60);
/// Nobody answers a dialog and asks for the next one this fast.
const NOBODY_BETWEEN: Duration = Duration::from_millis(350);
/// Dialogs opened over the full screen the page took. One is how a player or
/// a game asks whether to quit.
const DIALOGS_OVER_SCREEN: usize = 2;
const OVER_SCREEN_WINDOW: Duration = Duration::from_secs(30);
/// Times the page takes the screen back right after the person left it.
const SCREEN_RETAKEN: usize = 3;
const RETAKEN_AFTER: Duration = Duration::from_millis(1500);
const RETAKEN_WINDOW: Duration = Duration::from_secs(30);
/// Alerts whatever the person does between them. Questions are not counted,
/// nor what a page says about the answer: a list emptied row by row asks and
/// tells as often.
const ALERTS: usize = 6;
const ALERTS_WINDOW: Duration = Duration::from_secs(20);
/// Times the page asks again right after the person answered that they leave.
/// A link that turns out to be a download asks once more, but later.
const LEAVING_REFUSED: usize = 2;
const LEAVING_AGAIN: Duration = Duration::from_secs(3);
const LEAVING_WINDOW: Duration = Duration::from_secs(60);
/// Times Back was undone at once, by the page it left showing again. An editor
/// that asks before losing work does it once or twice.
const BACK_UNDONE: usize = 3;
/// The browser's own button and the history it changed tell of one press.
const SAME_PRESS: Duration = Duration::from_millis(250);
const UNDONE_AFTER: Duration = Duration::from_millis(1000);
const BACK_WINDOW: Duration = Duration::from_secs(30);
/// Entries added to the history this fast are not places anyone visited.
const FLOOD_ENTRIES: usize = 15;
const FLOOD_WINDOW: Duration = Duration::from_secs(2);
/// Entries in a row that show the same page: a map that writes where it is
/// into its address changes as fast, and adds none.
const FLOOD_REPEATS: usize = 10;
/// Backs that stay on a page whose history was flooded.
const BACKS_IN_FLOOD: usize = 3;
/// Different tell-tale things a page must say at once.
const TELLS: u8 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialog {
    /// Only something to read.
    Alert,
    /// A question or a field to fill.
    Question,
    /// "Leave this page?", when the person already asked to leave.
    Leaving,
}

/// What an observation comes to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use]
pub enum Verdict {
    Fine,
    /// Not clear yet: what the page says may settle it.
    Read,
    /// The page holds the person.
    Holds,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum State {
    #[default]
    Watching,
    Holding,
    /// The person chose to stay: the site is left alone until they leave it.
    LeftAlone,
}

/// Moments of one kind, as many as still count.
#[derive(Debug, Default)]
struct Moments(VecDeque<Instant>);

impl Moments {
    /// Adds one and says how many there were within `window`.
    fn add(&mut self, now: Instant, window: Duration) -> usize {
        while self
            .0
            .front()
            .is_some_and(|first| now.duration_since(*first) > window)
        {
            self.0.pop_front();
        }
        // A page that never stops costs no more than one that tripped.
        if self.0.len() >= 32 {
            self.0.pop_front();
        }
        self.0.push_back(now);
        self.0.len()
    }

    fn count(&self) -> usize {
        self.0.len()
    }

    fn clear(&mut self) {
        self.0.clear();
    }
}

#[derive(Debug, Default)]
pub struct ScamGuard {
    state: State,
    site: Option<String>,
    dialog_closed: Option<Instant>,
    unasked: Moments,
    alerts: Moments,
    /// The alerts that did not follow a question.
    unprompted: Moments,
    answered: Option<Dialog>,
    over_screen: Moments,
    /// When the person last left the page's full screen themselves.
    screen_left: Option<Instant>,
    retaken: Moments,
    let_leave: Option<Instant>,
    refused_leaving: Moments,
    back_pressed: Option<Instant>,
    last_back: Option<Instant>,
    /// The page shown, and the one the person last pressed Back on.
    shown: String,
    left: String,
    back_undone: Moments,
    back_followed: Moments,
    backs: Moments,
    entries: Moments,
    flooded: bool,
}

impl ScamGuard {
    /// Whether the page is being kept from asking anything more.
    pub fn holds(&self) -> bool {
        self.state == State::Holding
    }

    /// The person stays on the page.
    pub fn leave_alone(&mut self) {
        self.state = State::LeftAlone;
    }

    /// Another document is shown. Everything starts again on another site; on
    /// the same one a page that reloads itself is still the page it was.
    pub fn committed(&mut self, site: Option<&str>) -> Verdict {
        if site.is_none() || self.site.as_deref() != site {
            *self = Self {
                site: site.map(str::to_owned),
                shown: std::mem::take(&mut self.shown),
                ..Self::default()
            };
            return Verdict::Fine;
        }
        self.let_leave = None;
        self.flooded = false;
        self.entries.clear();
        self.backs.clear();
        if self.holds() {
            Verdict::Holds
        } else {
            Verdict::Fine
        }
    }

    /// The page opened a dialog. `over_screen` when it filled the screen at
    /// that moment, `touched` when the person did anything since the last
    /// dialog closed.
    pub fn dialog_opened(
        &mut self,
        dialog: Dialog,
        over_screen: bool,
        touched: bool,
        now: Instant,
    ) -> Verdict {
        if dialog == Dialog::Leaving {
            let again = self
                .let_leave
                .take()
                .is_some_and(|let_go| now.duration_since(let_go) < LEAVING_AGAIN);
            if !again {
                return Verdict::Fine;
            }
            let refused = self.refused_leaving.add(now, LEAVING_WINDOW);
            return self.judge(refused >= LEAVING_REFUSED, true);
        }
        let mut holds = false;
        let mut unclear = false;
        if dialog == Dialog::Alert {
            unclear |= self.alerts.add(now, ALERTS_WINDOW) * 2 >= ALERTS;
            if self.answered != Some(Dialog::Question) {
                holds |= self.unprompted.add(now, ALERTS_WINDOW) >= ALERTS;
            }
        }
        if over_screen {
            holds |= self.over_screen.add(now, OVER_SCREEN_WINDOW) >= DIALOGS_OVER_SCREEN;
            unclear = true;
        }
        let nobody = self
            .dialog_closed
            .is_some_and(|closed| !touched || now.duration_since(closed) < NOBODY_BETWEEN);
        if nobody {
            // The dialog before it is the first of the row.
            let row = self.unasked.add(now, UNASKED_WINDOW) + 1;
            holds |= row >= UNASKED_DIALOGS;
            unclear |= row * 2 > UNASKED_DIALOGS;
        } else {
            self.unasked.clear();
        }
        self.judge(holds, unclear)
    }

    /// The dialog was answered; `accepted` lets the person leave when it asked
    /// about that.
    pub fn dialog_closed(&mut self, dialog: Dialog, accepted: bool, now: Instant) {
        match dialog {
            Dialog::Alert | Dialog::Question => {
                self.dialog_closed = Some(now);
                self.answered = Some(dialog);
            }
            Dialog::Leaving => self.let_leave = accepted.then_some(now),
        }
    }

    /// The person pressed Escape while the page filled the screen.
    pub fn escape_pressed(&mut self, now: Instant) -> Verdict {
        // The press before this one did not end full screen: the page took the
        // keyboard, as games played over the network do too.
        let ignored = self.screen_left.replace(now).is_some();
        self.judge(false, ignored)
    }

    /// The page filled the screen.
    pub fn screen_taken(&mut self, now: Instant) -> Verdict {
        let back = self
            .screen_left
            .take()
            .is_some_and(|left| now.duration_since(left) < RETAKEN_AFTER);
        if !back {
            return Verdict::Fine;
        }
        let times = self.retaken.add(now, RETAKEN_WINDOW);
        self.judge(times >= SCREEN_RETAKEN, true)
    }

    /// The page took the pointer while it filled the screen, as games do.
    pub fn pointer_taken(&mut self) -> Verdict {
        self.judge(false, true)
    }

    /// Whether the history changed too fast for anyone to have made it, and is
    /// worth counting for `went_through`.
    pub fn flooded(&self) -> bool {
        self.flooded
    }

    /// The person pressed Back.
    pub fn back(&mut self, now: Instant) {
        self.back_pressed = Some(now);
        let told = self
            .last_back
            .is_some_and(|last| now.duration_since(last) < SAME_PRESS);
        if !told {
            self.last_back = Some(now);
            self.backs.add(now, BACK_WINDOW);
            self.left = self.shown.clone();
        }
    }

    /// How many entries in a row show the page the person pressed Back on.
    pub fn went_through(&mut self, repeats: usize) -> Verdict {
        let flooded = self.flooded && repeats >= FLOOD_REPEATS;
        self.judge(flooded && self.backs.count() >= BACKS_IN_FLOOD, flooded)
    }

    /// The history changed. `added` when that put an entry on its end,
    /// `fresh` when the entry is another document, `page` the address shown.
    pub fn history_changed(
        &mut self,
        added: bool,
        fresh: bool,
        page: &str,
        now: Instant,
    ) -> Verdict {
        page.split('#')
            .next()
            .unwrap_or_default()
            .clone_into(&mut self.shown);
        if !added {
            return Verdict::Fine;
        }
        if !fresh && self.entries.add(now, FLOOD_WINDOW) >= FLOOD_ENTRIES {
            self.flooded = true;
        }
        let at_once = self
            .back_pressed
            .take()
            .is_some_and(|back| now.duration_since(back) < UNDONE_AFTER);
        if !at_once {
            return Verdict::Fine;
        }
        if self.shown == self.left {
            let times = self.back_undone.add(now, BACK_WINDOW);
            return self.judge(times >= BACK_UNDONE, times > 1);
        }
        // Another page: more likely someone quick, who went back to a list and
        // opened the next thing in it.
        let times = self.back_followed.add(now, BACK_WINDOW);
        self.judge(false, times >= BACK_UNDONE)
    }

    /// What the page says, asked for after `Verdict::Read`.
    pub fn read(&mut self, text: &str) -> Verdict {
        let holds = tells(text) >= TELLS;
        self.judge(holds, false)
    }

    fn judge(&mut self, holds: bool, unclear: bool) -> Verdict {
        match self.state {
            State::Watching if holds => {
                self.state = State::Holding;
                Verdict::Holds
            }
            State::Watching if unclear => Verdict::Read,
            _ => Verdict::Fine,
        }
    }
}

/// The most of a page's text that is looked at.
pub const MAX_TEXT: usize = 20_000;

/// How many different tell-tale things a page says: a number to call for help,
/// an infection, a computer that is blocked or must not be turned off, and the
/// name of a company that never says so in a web page.
fn tells(text: &str) -> u8 {
    let text: String = text
        .chars()
        .take(MAX_TEXT)
        .collect::<String>()
        .to_lowercase();
    let said = |words: &[&str]| words.iter().any(|word| text.contains(word));
    u8::from(asks_for_a_call(&text))
        + u8::from(said(INFECTED))
        + u8::from(said(BLOCKED))
        + u8::from(said(COMPANIES))
}

const COMPANIES: &[&str] = &[
    "microsoft",
    "windows defender",
    "windows security",
    "windows support",
    "apple support",
    "applecare",
    "mcafee",
    "norton",
    "kaspersky",
    "avast",
    "bitdefender",
];

/// Stems, so that they are met in most of their forms.
const INFECTED: &[&str] = &[
    "infected",
    "infecté",
    "infectado",
    "infettato",
    "infiziert",
    "zainfekowan",
    "заражен",
    "заражён",
    "заражено",
    "virüs bulaş",
    "trojan",
    "cheval de troie",
    "troyano",
    "троян",
    "spyware",
    "logiciel espion",
    "virus detected",
    "virus found",
    "virus détecté",
    "viren gefunden",
    "virus detectado",
    "virus rilevat",
    "感染しています",
    "感染しました",
    "감염되었",
    "已感染",
    "已被感染",
    "已中毒",
];

const BLOCKED: &[&str] = &[
    "computer has been blocked",
    "computer has been locked",
    "computer is blocked",
    "computer is locked",
    "computer was blocked",
    "computer was locked",
    "pc has been blocked",
    "pc has been locked",
    "pc is blocked",
    "access to this pc",
    "do not shut down",
    "do not restart",
    "do not turn off",
    "do not close this",
    "ordinateur a été bloqué",
    "ordinateur est bloqué",
    "ordinateur bloqué",
    "pc est bloqué",
    "n'éteignez pas",
    "ne pas éteindre",
    "ne redémarrez pas",
    "computer wurde gesperrt",
    "computer ist gesperrt",
    "computer wurde blockiert",
    "pc wurde gesperrt",
    "schalten sie ihren computer nicht aus",
    "equipo ha sido bloqueado",
    "ordenador ha sido bloqueado",
    "computadora ha sido bloqueada",
    "equipo está bloqueado",
    "no apague",
    "computer è stato bloccato",
    "computer è bloccato",
    "non spegnere",
    "computador foi bloqueado",
    "computador está bloqueado",
    "não desligue",
    "компьютер заблокирован",
    "не выключайте",
    "комп'ютер заблоковано",
    "bilgisayarınız kilitlendi",
    "bilgisayarınız engellendi",
    "ロックされました",
    "ブロックされました",
    "電源を切らないで",
    "차단되었습니다",
    "잠겼습니다",
    "已被锁定",
    "已被鎖定",
    "请勿关机",
    "請勿關機",
];

const CALL: &[&str] = &[
    "call",
    "support",
    "helpline",
    "toll",
    "technician",
    "appel",
    "assistance",
    "technicien",
    "anruf",
    "rufen",
    "hotline",
    "llame",
    "llamar",
    "soporte",
    "chiama",
    "assistenza",
    "ligue",
    "suporte",
    "звоните",
    "позвоните",
    "поддержк",
    "підтримк",
    "arayın",
    "destek",
    "電話",
    "サポート",
    "전화",
    "지원",
    "致电",
    "致電",
    "拨打",
    "撥打",
    "支持",
];

/// A telephone number close to words that ask to ring it.
fn asks_for_a_call(text: &str) -> bool {
    const NEAR: usize = 60;
    let letters: Vec<char> = text.chars().collect();
    let mut at = 0;
    while at < letters.len() {
        if !(letters[at].is_ascii_digit() || matches!(letters[at], '+' | '(')) {
            at += 1;
            continue;
        }
        let start = at;
        let mut digits = 0;
        while at < letters.len()
            && (letters[at].is_ascii_digit()
                || matches!(
                    letters[at],
                    '+' | '(' | ')' | '-' | '.' | ' ' | '\u{a0}' | '\u{2011}'
                ))
        {
            digits += usize::from(letters[at].is_ascii_digit());
            at += 1;
        }
        // Shorter is a year or a price, longer is an identifier.
        if !(9..=14).contains(&digits) {
            continue;
        }
        let around: String = letters[start.saturating_sub(NEAR)..(at + NEAR).min(letters.len())]
            .iter()
            .collect();
        if CALL.iter().any(|word| around.contains(word)) {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCAM: &str = "Microsoft Windows Security. Your computer has been locked. \
        Trojan spyware found. Do not restart. Call support: +1 (888) 555-0142";

    const PAGE: &str = "https://page.example/";

    fn at(start: Instant, ms: u64) -> Instant {
        start + Duration::from_millis(ms)
    }

    /// A page of one site, with a clock that starts now.
    fn page() -> (ScamGuard, Instant) {
        let mut guard = ScamGuard::default();
        let now = Instant::now();
        assert_eq!(guard.committed(Some("page.example")), Verdict::Fine);
        assert_eq!(guard.history_changed(true, true, PAGE, now), Verdict::Fine);
        (guard, now)
    }

    /// Opens dialogs one after another, `gap` after the last was answered.
    fn dialogs(
        guard: &mut ScamGuard,
        start: Instant,
        kind: Dialog,
        count: u64,
        gap: u64,
        touched: bool,
    ) -> Vec<Verdict> {
        let turn = gap + 500;
        (0..count)
            .map(|index| {
                let verdict = guard.dialog_opened(kind, false, touched, at(start, index * turn));
                guard.dialog_closed(kind, true, at(start, index * turn + 500));
                verdict
            })
            .collect()
    }

    #[test]
    fn a_page_that_opens_dialogs_by_itself_again_and_again_holds() {
        let (mut guard, start) = page();
        let verdicts = dialogs(&mut guard, start, Dialog::Question, 5, 10, true);
        assert_eq!(
            verdicts,
            [
                Verdict::Fine,
                Verdict::Fine,
                Verdict::Read,
                Verdict::Holds,
                Verdict::Fine
            ]
        );
        assert!(guard.holds());
        // One that waits a while, with nobody at the computer between.
        let (mut guard, start) = page();
        assert!(
            dialogs(&mut guard, start, Dialog::Alert, 4, 5_000, false).contains(&Verdict::Holds)
        );
        // One that keeps on while the pointer moves.
        let (mut guard, start) = page();
        assert!(dialogs(&mut guard, start, Dialog::Alert, 6, 1_000, true).contains(&Verdict::Holds));
    }

    #[test]
    fn the_dialogs_of_ordinary_web_apps_are_left_alone() {
        // A list emptied row by row: asked, answered, told, and again.
        let (mut guard, start) = page();
        for row in 0..10 {
            let row = row * 2_500;
            for (kind, touched, ms) in [(Dialog::Question, true, 0), (Dialog::Alert, false, 900)] {
                let verdict = guard.dialog_opened(kind, false, touched, at(start, row + ms));
                assert_ne!(verdict, Verdict::Holds, "row {row}");
                guard.dialog_closed(kind, true, at(start, row + ms + 800));
            }
            assert!(!guard.holds());
        }
        // A form that reports three things in a row.
        let (mut guard, start) = page();
        assert!(!dialogs(&mut guard, start, Dialog::Alert, 3, 5, true).contains(&Verdict::Holds));
        // A reminder every quarter of an hour, nobody at the computer.
        let (mut guard, start) = page();
        assert!(
            dialogs(&mut guard, start, Dialog::Alert, 20, 900_000, false)
                .iter()
                .all(|verdict| *verdict == Verdict::Fine)
        );
    }

    #[test]
    fn dialogs_over_the_full_screen_a_page_took_hold_the_second_time() {
        let (mut guard, start) = page();
        assert_eq!(
            guard.dialog_opened(Dialog::Alert, true, true, start),
            Verdict::Read
        );
        guard.dialog_closed(Dialog::Alert, true, at(start, 900));
        assert_eq!(
            guard.dialog_opened(Dialog::Alert, true, true, at(start, 4_000)),
            Verdict::Holds
        );
    }

    #[test]
    fn a_game_that_asks_whether_to_quit_and_a_player_are_left_alone() {
        let (mut guard, start) = page();
        // Full screen for hours, left with Escape, taken again by a click.
        for round in 0..20 {
            let round = round * 60_000;
            assert_eq!(guard.screen_taken(at(start, round)), Verdict::Fine);
            assert_eq!(
                guard.escape_pressed(at(start, round + 50_000)),
                Verdict::Fine
            );
        }
        // The pointer is what a game plays with.
        assert_eq!(guard.pointer_taken(), Verdict::Read);
        assert_eq!(
            guard.read("Paused. Press Escape to resume. Quit game?"),
            Verdict::Fine
        );
        let asked = guard.dialog_opened(Dialog::Question, true, true, at(start, 2_000_000));
        assert_eq!(asked, Verdict::Read);
        assert_eq!(guard.read("Quit to menu?"), Verdict::Fine);
        assert!(!guard.holds());
    }

    #[test]
    fn a_page_that_takes_the_screen_back_right_after_escape_holds() {
        let (mut guard, start) = page();
        assert_eq!(guard.screen_taken(start), Verdict::Fine);
        let mut verdicts = Vec::new();
        for round in 0..3 {
            let round = 5_000 + round * 5_000;
            assert_eq!(guard.escape_pressed(at(start, round)), Verdict::Fine);
            verdicts.push(guard.screen_taken(at(start, round + 300)));
        }
        assert_eq!(verdicts, [Verdict::Read, Verdict::Read, Verdict::Holds]);
    }

    #[test]
    fn a_page_that_takes_the_keyboard_is_judged_by_what_it_says() {
        let (mut guard, start) = page();
        assert_eq!(guard.screen_taken(start), Verdict::Fine);
        assert_eq!(guard.escape_pressed(at(start, 1_000)), Verdict::Fine);
        // A game keeps Escape for its menu, for as long as it is played.
        for press in 2..40 {
            let pressed = guard.escape_pressed(at(start, press * 1_000));
            assert_eq!(pressed, Verdict::Read);
            assert_eq!(guard.read("Paused. Resume. Quit to desktop"), Verdict::Fine);
        }
        assert_eq!(guard.escape_pressed(at(start, 50_000)), Verdict::Read);
        assert_eq!(guard.read(SCAM), Verdict::Holds);
    }

    #[test]
    fn asking_again_right_after_letting_leave_holds_but_a_question_kept_does_not() {
        // An editor with unsaved work, left and stayed on five times.
        let (mut guard, start) = page();
        for round in 0..5 {
            let round = round * 2_000;
            let verdict = guard.dialog_opened(Dialog::Leaving, false, true, at(start, round));
            assert_eq!(verdict, Verdict::Fine);
            guard.dialog_closed(Dialog::Leaving, false, at(start, round + 900));
        }
        // Links that turn out to be downloads: let go, still there, later again.
        for round in 0..5 {
            let round = 60_000 + round * 8_000;
            let verdict = guard.dialog_opened(Dialog::Leaving, false, true, at(start, round));
            assert_eq!(verdict, Verdict::Fine);
            guard.dialog_closed(Dialog::Leaving, true, at(start, round + 900));
        }
        let (mut guard, start) = page();
        let mut verdicts = Vec::new();
        for round in 0..3 {
            let round = round * 1_000;
            verdicts.push(guard.dialog_opened(Dialog::Leaving, false, true, at(start, round)));
            guard.dialog_closed(Dialog::Leaving, true, at(start, round + 400));
        }
        assert_eq!(verdicts, [Verdict::Fine, Verdict::Read, Verdict::Holds]);
    }

    #[test]
    fn a_page_that_undoes_back_each_time_holds() {
        let (mut guard, start) = page();
        let mut verdicts = Vec::new();
        for round in 0..3 {
            let round = round * 3_000;
            guard.back(at(start, round));
            assert_eq!(
                guard.history_changed(false, false, PAGE, at(start, round + 20)),
                Verdict::Fine
            );
            verdicts.push(guard.history_changed(true, false, PAGE, at(start, round + 40)));
        }
        assert_eq!(verdicts, [Verdict::Fine, Verdict::Read, Verdict::Holds]);
    }

    #[test]
    fn a_page_that_sends_back_to_itself_each_time_holds() {
        let (mut guard, start) = page();
        let mut verdicts = Vec::new();
        for round in 0..3 {
            let round = round * 4_000;
            guard.back(at(start, round));
            // The page before it, of the same site, opens this one again.
            assert_eq!(guard.committed(Some("page.example")), Verdict::Fine);
            let there = guard.history_changed(false, true, PAGE, at(start, round + 200));
            assert_eq!(there, Verdict::Fine);
            assert_eq!(guard.committed(Some("page.example")), Verdict::Fine);
            verdicts.push(guard.history_changed(true, true, PAGE, at(start, round + 500)));
        }
        assert_eq!(verdicts, [Verdict::Fine, Verdict::Read, Verdict::Holds]);
    }

    #[test]
    fn opening_the_next_thing_in_a_list_right_after_back_is_left_alone() {
        let (mut guard, start) = page();
        let mut verdicts = Vec::new();
        let _ = guard.history_changed(true, false, "https://page.example/item/0", start);
        for item in 1..6 {
            let round = item * 1_500;
            let next = format!("https://page.example/item/{item}");
            guard.back(at(start, round));
            let _ = guard.history_changed(false, false, PAGE, at(start, round + 20));
            verdicts.push(guard.history_changed(true, false, &next, at(start, round + 700)));
        }
        // At most a look at what the page says.
        assert_eq!(verdicts[..2], [Verdict::Fine; 2]);
        assert_eq!(verdicts[2..], [Verdict::Read; 3]);
        assert_eq!(guard.read("Our holiday in the mountains"), Verdict::Fine);
        assert!(!guard.holds());
    }

    #[test]
    fn a_flooded_history_holds_once_back_goes_nowhere() {
        let (mut guard, start) = page();
        for entry in 0..40 {
            assert_eq!(
                guard.history_changed(true, false, PAGE, at(start, entry)),
                Verdict::Fine
            );
        }
        // Harmless until the person wants out.
        assert!(guard.flooded() && !guard.holds());
        let verdicts: Vec<_> = (0..3)
            .map(|n| {
                guard.back(at(start, 9_000 + n * 800));
                guard.went_through(40)
            })
            .collect();
        assert_eq!(verdicts, [Verdict::Read, Verdict::Read, Verdict::Holds]);
    }

    #[test]
    fn one_press_told_twice_counts_once() {
        let (mut guard, start) = page();
        for entry in 0..40 {
            let _ = guard.history_changed(true, false, PAGE, at(start, entry));
        }
        for press in 0..2 {
            let press = 9_000 + press * 900;
            guard.back(at(start, press));
            guard.back(at(start, press + 30));
            assert_eq!(guard.went_through(40), Verdict::Read);
        }
    }

    #[test]
    fn a_map_that_writes_its_place_into_the_address_is_left_alone() {
        let (mut guard, start) = page();
        for change in 0..200 {
            assert_eq!(
                guard.history_changed(true, false, PAGE, at(start, change * 100)),
                Verdict::Fine
            );
        }
        for step in 0..6 {
            guard.back(at(start, 25_000 + step * 700));
            assert_eq!(guard.went_through(2), Verdict::Fine);
        }
    }

    #[test]
    fn going_back_through_a_single_page_app_is_left_alone() {
        let (mut guard, start) = page();
        // Forty videos, one every half minute, then back through ten of them.
        for video in 0..40 {
            assert_eq!(
                guard.history_changed(true, false, PAGE, at(start, video * 30_000)),
                Verdict::Fine
            );
        }
        assert!(!guard.flooded());
        for step in 0..10 {
            let now = at(start, 1_300_000 + step * 700);
            guard.back(now);
            assert_eq!(
                guard.history_changed(false, false, PAGE, now),
                Verdict::Fine
            );
        }
        // One link followed after each Back is not the page undoing it.
        let (mut guard, start) = page();
        for step in 0..10 {
            let step = step * 4_000;
            guard.back(at(start, step));
            assert_eq!(
                guard.history_changed(true, false, PAGE, at(start, step + 2_000)),
                Verdict::Fine
            );
        }
    }

    #[test]
    fn words_settle_a_case_that_is_not_clear_and_never_count_alone() {
        let (mut guard, start) = page();
        assert_eq!(
            guard.dialog_opened(Dialog::Alert, true, true, start),
            Verdict::Read
        );
        assert_eq!(guard.read(SCAM), Verdict::Holds);
        // Nothing asks what a page says before it does something: a page that
        // only fills the screen or only opens one dialog is never read.
        let (mut guard, start) = page();
        assert_eq!(guard.screen_taken(start), Verdict::Fine);
        assert_eq!(
            guard.dialog_opened(Dialog::Alert, false, true, start),
            Verdict::Fine
        );
    }

    #[test]
    fn what_a_page_says_needs_several_tells_at_once() {
        for scam in [
            SCAM,
            "Votre ordinateur a été bloqué. Virus détecté. Appelez l'assistance Microsoft au 01 86 26 00 00",
            "Ihr Computer wurde gesperrt! Infiziert mit Trojanern. Microsoft Hotline 0800 123 4567 89",
            "お使いのパソコンは感染しています。Microsoft サポート 電話 050-5555-0100",
        ] {
            assert!(tells(scam) >= TELLS, "{scam}");
        }
        for fine in [
            "Contact Microsoft support: call +1 800 642 7676, Monday to Friday",
            "How to remove a trojan with Windows Defender",
            "Your order 1234567890123456 was sent. Support is here to help",
            "Your account is locked. Call support at 01 23 45 67 89",
            "Boss infected! Do not turn off the console while saving",
            "",
        ] {
            assert!(tells(fine) < TELLS, "{fine}");
        }
    }

    #[test]
    fn a_number_counts_only_beside_words_that_ask_to_ring_it() {
        assert!(asks_for_a_call("call now 1-888-555-0142"));
        assert!(asks_for_a_call("appelez le 01.86.26.00.00"));
        assert!(!asks_for_a_call("item 1888555014 in the catalogue"));
        assert!(!asks_for_a_call("support in 2026"));
        assert!(!asks_for_a_call("call 12345678901234567890"));
        assert!(!asks_for_a_call(&format!(
            "call{}1885550142",
            " word".repeat(40)
        )));
    }

    #[test]
    fn staying_leaves_the_site_alone_until_another_is_visited() {
        let (mut guard, start) = page();
        assert!(dialogs(&mut guard, start, Dialog::Alert, 4, 5, true).contains(&Verdict::Holds));
        guard.leave_alone();
        assert!(!guard.holds());
        assert!(
            dialogs(&mut guard, at(start, 9_000), Dialog::Alert, 9, 5, true)
                .iter()
                .all(|verdict| *verdict == Verdict::Fine)
        );
        assert_eq!(guard.committed(Some("page.example")), Verdict::Fine);
        assert_eq!(guard.pointer_taken(), Verdict::Fine);
        assert_eq!(guard.committed(Some("other.example")), Verdict::Fine);
        assert_eq!(guard.pointer_taken(), Verdict::Read);
    }

    #[test]
    fn a_page_that_reloads_itself_is_still_the_page_it_was() {
        let (mut guard, start) = page();
        // One alert on each load.
        let mut verdicts = Vec::new();
        for load in 0..4 {
            let load = load * 700;
            assert_eq!(guard.committed(Some("page.example")), Verdict::Fine);
            verdicts.push(guard.dialog_opened(Dialog::Alert, false, false, at(start, load)));
            guard.dialog_closed(Dialog::Alert, true, at(start, load + 400));
        }
        assert_eq!(verdicts.last(), Some(&Verdict::Holds));
        assert_eq!(guard.committed(Some("page.example")), Verdict::Holds);
        assert_eq!(guard.committed(Some("other.example")), Verdict::Fine);
        assert!(!guard.holds());
        // A document with no site, a blank one, never carries anything over.
        assert_eq!(guard.committed(None), Verdict::Fine);
    }

    #[test]
    fn a_page_that_never_stops_costs_no_memory() {
        let (mut guard, start) = page();
        for entry in 0..100_000 {
            let _ = guard.history_changed(true, false, PAGE, at(start, entry / 1_000));
        }
        assert!(guard.entries.0.len() <= 32);
    }
}
