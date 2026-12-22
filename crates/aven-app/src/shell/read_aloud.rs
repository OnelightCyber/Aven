//! Read aloud: the page in front of the focused window, read by a voice
//! installed on the PC. The shell picks the page and the speed; the engine
//! asks the page; the page's text never comes through here.

use super::*;
use aven_core::read_aloud::{Action, State};
use std::sync::atomic::{AtomicBool, Ordering};

/// A reading is the page's that started it: the controls keep reaching it
/// while the person looks at another tab.
pub(super) struct Reading {
    tab: ItemId,
    /// As the page last answered.
    going_on: Arc<AtomicBool>,
}

impl Reading {
    pub(super) fn is_of(&self, tab: ItemId) -> bool {
        self.tab == tab
    }
}

impl Shell {
    /// Whether this tab is reading its page aloud, paused included.
    pub(super) fn is_reading(&self, id: ItemId) -> bool {
        self.reading
            .as_ref()
            .is_some_and(|reading| reading.is_of(id) && reading.going_on.load(Ordering::Acquire))
    }

    pub(super) fn read_aloud(&mut self, action: Action, reply: std::sync::mpsc::SyncSender<State>) {
        let front = self.windows.focused().and_then(|window| window.active);
        let before = self
            .reading
            .as_ref()
            .map(|reading| reading.tab)
            .filter(|id| self.is_reading(*id));
        let starts = matches!(action, Action::Start { .. });
        let Some(id) = before
            .filter(|_| !starts)
            .or(front)
            .filter(|id| self.items.tab(*id).is_some_and(TabState::has_view))
        else {
            self.reading = None;
            let _ = reply.send(State::Unavailable);
            return;
        };
        let action = match action {
            Action::Start { .. } => {
                // One voice at a time.
                if let Some(other) = before.filter(|other| *other != id) {
                    self.engine
                        .read_aloud(other, Action::Stop, Box::new(|_| ()));
                }
                Action::Start {
                    rate_percent: aven_core::read_aloud::rate_percent(
                        self.store
                            .app_setting(aven_core::read_aloud::RATE_SETTING)
                            .as_deref(),
                    ),
                }
            }
            other => other,
        };
        let going_on = match self.reading.take().filter(|reading| reading.is_of(id)) {
            Some(reading) => reading.going_on,
            None => Arc::default(),
        };
        self.reading = Some(Reading {
            tab: id,
            going_on: going_on.clone(),
        });
        self.engine.read_aloud(
            id,
            action,
            Box::new(move |state| {
                going_on.store(
                    matches!(state, State::Speaking | State::Paused),
                    Ordering::Release,
                );
                let _ = reply.send(state);
            }),
        );
    }
}
