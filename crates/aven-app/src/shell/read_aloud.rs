//! Read aloud: the page in front of the focused window, read by a voice
//! installed on the PC. The shell picks the page and the speed; the engine
//! asks the page; the page's text never comes through here.

use super::*;
use aven_core::read_aloud::{Action, State};

impl Shell {
    pub(super) fn read_aloud(&mut self, action: Action, reply: std::sync::mpsc::SyncSender<State>) {
        let Some(id) = self
            .windows
            .focused()
            .and_then(|window| window.active)
            .filter(|id| self.items.tab(*id).is_some_and(TabState::has_view))
        else {
            let _ = reply.send(State::Unavailable);
            return;
        };
        let action = match action {
            Action::Start { .. } => Action::Start {
                rate_percent: aven_core::read_aloud::rate_percent(
                    self.store
                        .app_setting(aven_core::read_aloud::RATE_SETTING)
                        .as_deref(),
                ),
            },
            other => other,
        };
        self.engine.read_aloud(
            id,
            action,
            Box::new(move |state| {
                let _ = reply.send(state);
            }),
        );
    }
}
