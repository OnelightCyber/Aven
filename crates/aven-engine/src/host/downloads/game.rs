//! Downloads that wait for a game. What is under way when a game comes to the
//! front is paused, and resumed once the game is gone; the person's own
//! pauses and resumes always win. A download started during the game is
//! theirs and is not touched.
#![cfg_attr(not(target_os = "windows"), allow(dead_code))]

use super::*;

/// How many times a download is taken up again after a game before it is left
/// paused for the person: a server may have closed the connection meanwhile.
const TRIES: u8 = 2;

/// Where one download stands with game mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum ForGame {
    /// Game mode did nothing to it, and may pause it.
    #[default]
    Free,
    /// Paused for the game, and to be resumed after it.
    Held { tries: u8 },
    /// Resumed after the game; no byte has arrived yet.
    Returning { tries: u8 },
    /// The person resumed it during a game, or it did not come back on its
    /// own: game mode leaves it to them.
    Theirs,
}

impl ForGame {
    pub(super) fn held(self) -> bool {
        matches!(self, Self::Held { .. })
    }

    /// Whether a new game may pause it.
    fn may_wait(self) -> bool {
        matches!(self, Self::Free | Self::Returning { .. })
    }

    /// The transfer stopped by itself. What the download becomes, and the
    /// error to show: none while Aven will still try again.
    pub(super) fn interrupted(self, error: DownloadError) -> (Self, Option<DownloadError>) {
        match self {
            Self::Held { tries } => (Self::Held { tries }, None),
            Self::Returning { tries } if tries < TRIES => (Self::Held { tries }, None),
            Self::Returning { .. } => (Self::Theirs, Some(error)),
            Self::Free | Self::Theirs => (self, Some(error)),
        }
    }

    /// Bytes arrive again: the pause left nothing behind.
    pub(super) fn receiving(self) -> Self {
        match self {
            Self::Returning { .. } => Self::Free,
            other => other,
        }
    }
}

/// Whether a download is worth pausing and can be taken up again: it comes
/// from a web server, which said how long it is, and is not nearly done.
/// What a page made in its own memory uses no network, and a stream of
/// unknown length could only start over.
pub(super) fn can_wait(fetched: bool, received: u64, total: Option<u64>) -> bool {
    fetched && total.is_some_and(|total| total > received)
}

#[cfg(target_os = "windows")]
impl Transfer {
    /// The page that started it is still there, or game mode is why the
    /// download outlived it.
    pub(super) fn may_continue(&self) -> bool {
        retry_source_alive(&self.native.permit)
            || (self.game != ForGame::Free && self.native.permit.download_only())
    }
}

impl Transfer {
    pub(super) fn view(&self) -> DownloadView {
        #[cfg_attr(not(target_os = "windows"), allow(unused_mut))]
        let mut view = self.record.view();
        #[cfg(target_os = "windows")]
        {
            view.held_for_game = self.game.held() && self.record.state == DownloadState::Paused;
        }
        view
    }
}

#[cfg(target_os = "windows")]
impl Downloads {
    /// A game came to the front, or is gone for good.
    pub(crate) fn hold_for_game(self: &Rc<Self>, on: bool) {
        if self.game_hold.replace(on) == on {
            return;
        }
        if !on {
            self.resume_after_game();
            return;
        }
        let waiting: Vec<_> = {
            let mut active = self.active.borrow_mut();
            active
                .iter_mut()
                .filter(|(_, transfer)| {
                    transfer.game.may_wait()
                        && can_wait(
                            transfer.fetched,
                            transfer.record.received,
                            transfer.record.total,
                        )
                        && may_pause(
                            transfer.record.state,
                            transfer.cancelling,
                            transfer.user_pausing,
                            transfer.persisting_terminal,
                            transfer.destination.is_some(),
                        )
                })
                .map(|(id, transfer)| {
                    transfer.user_pausing = true;
                    transfer.game = ForGame::Held { tries: 0 };
                    (*id, transfer.native.clone())
                })
                .collect()
        };
        // No RefCell borrow crosses a COM call.
        for (id, native) in waiting {
            if !platform::pause(&native) {
                if let Some(transfer) = self.active.borrow_mut().get_mut(&id) {
                    transfer.user_pausing = false;
                    transfer.game = ForGame::Free;
                }
            }
        }
    }

    /// WebView2 says this one could not be resumed later, so it does not wait
    /// for the game: it goes on at once.
    pub(super) fn undo_game_pause(&self, id: DownloadId) {
        let native = {
            let mut active = self.active.borrow_mut();
            let Some(transfer) = active.get_mut(&id).filter(|transfer| {
                transfer.game.held()
                    && transfer.record.state == DownloadState::Paused
                    && !transfer.cancelling
            }) else {
                return;
            };
            transfer.game = ForGame::Theirs;
            transfer.record.state = DownloadState::Receiving;
            transfer.record.revision += 1;
            transfer.native.clone()
        };
        if !platform::carry_on(&native) {
            self.pause(id, DownloadError::Unavailable);
        }
    }

    /// Takes up again what waited for a game that is gone. Also run on the
    /// timer, for a pause that settled only after the game left.
    pub(super) fn resume_after_game(self: &Rc<Self>) {
        if self.game_hold.get() || self.stopping.get() {
            return;
        }
        let waited: Vec<_> = self
            .active
            .borrow_mut()
            .iter_mut()
            .filter(|(_, transfer)| {
                transfer.record.state == DownloadState::Paused && !transfer.cancelling
            })
            .filter_map(|(id, transfer)| match transfer.game {
                ForGame::Held { tries } => {
                    transfer.game = ForGame::Returning { tries: tries + 1 };
                    Some((*id, transfer.partition, tries))
                }
                _ => None,
            })
            .collect();
        for (id, partition, tries) in waited {
            let Err(error) = self.resume(partition, id) else {
                continue;
            };
            if let Some(transfer) = self
                .active
                .borrow_mut()
                .get_mut(&id)
                .filter(|transfer| transfer.record.state == DownloadState::Paused)
            {
                if error == DownloadError::Capacity {
                    // Too much at once: its turn comes on a later tick.
                    transfer.game = ForGame::Held { tries };
                    continue;
                }
                // It stays where it is, whole, for the person to resume.
                transfer.game = ForGame::Theirs;
                transfer.record.error = Some(error);
                transfer.deadline =
                    DecisionDeadline::new(DecisionPhase::UserPaused, Instant::now());
                transfer.record.revision += 1;
            } else {
                continue;
            }
            self.persist(id);
            self.changed(partition.profile());
        }
    }

    /// The person pauses a download that waits for a game: it stays paused
    /// after it. False when game mode has nothing to do with it.
    pub(super) fn take_over_game_pause(&self, partition: Partition, id: DownloadId) -> bool {
        {
            let mut active = self.active.borrow_mut();
            let Some(transfer) = active.get_mut(&id).filter(|transfer| {
                transfer.partition == partition
                    && transfer.game.held()
                    && !transfer.cancelling
                    && !transfer.persisting_terminal
            }) else {
                return false;
            };
            transfer.game = ForGame::Theirs;
            transfer.record.revision += 1;
        }
        self.persist(id);
        self.changed(partition.profile());
        true
    }

    /// The person resumed it: this game, and the next, leave it running.
    pub(super) fn resumed_by_person(&self, id: DownloadId) {
        if let Some(transfer) = self.active.borrow_mut().get_mut(&id) {
            if transfer.game != ForGame::Free || self.game_hold.get() {
                transfer.game = ForGame::Theirs;
            }
        }
    }

    /// How many downloads wait for a game right now.
    pub(crate) fn held_for_game(&self) -> usize {
        self.active.try_borrow().map_or(0, |active| {
            active
                .values()
                .filter(|transfer| transfer.game.held() && !transfer.record.state.terminal())
                .count()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_download_that_can_be_taken_up_again_waits() {
        assert!(can_wait(true, 10, Some(100)));
        assert!(!can_wait(false, 10, Some(100)), "made in the page's memory");
        assert!(!can_wait(true, 10, None), "of unknown length");
        assert!(!can_wait(true, 0, Some(0)));
        assert!(!can_wait(true, 100, Some(100)), "all of it is here");
    }

    #[test]
    fn what_the_person_resumed_is_not_paused_again() {
        assert!(ForGame::Free.may_wait());
        assert!(ForGame::Returning { tries: 1 }.may_wait());
        assert!(!ForGame::Theirs.may_wait());
        assert!(!ForGame::Held { tries: 0 }.may_wait());
    }

    #[test]
    fn a_server_that_gave_up_is_asked_again_and_then_the_person_decides() {
        let lost = DownloadError::ConnectionLost;
        // During the game nothing is shown as wrong: it is tried afterwards.
        let held = ForGame::Held { tries: 0 };
        assert_eq!(held.interrupted(lost), (held, None));
        // After it, once more by itself.
        assert_eq!(
            ForGame::Returning { tries: 1 }.interrupted(lost),
            (ForGame::Held { tries: 1 }, None)
        );
        assert_eq!(
            ForGame::Returning { tries: TRIES }.interrupted(lost),
            (ForGame::Theirs, Some(lost))
        );
        // Bytes that arrive end the story; a later loss is an ordinary one.
        let back = ForGame::Returning { tries: 1 }.receiving();
        assert_eq!(back, ForGame::Free);
        assert_eq!(back.interrupted(lost), (ForGame::Free, Some(lost)));
        assert_eq!(ForGame::Theirs.receiving(), ForGame::Theirs);
    }

    #[test]
    fn the_page_going_away_leaves_only_its_download_behind() {
        let token = Arc::new(AtomicBool::new(true));
        let permit = EventPermit::bound(&token);
        assert!(!permit.download_only());
        assert!(permit.retire_for_download());
        assert!(permit.download_only() && !retry_source_alive(&permit));
        permit.revoke();
        assert!(!permit.download_only(), "a dead browser holds nothing");
    }
}
