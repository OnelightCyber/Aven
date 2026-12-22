//! Closing the tabs of a space that show what another of its tabs shows.
//!
//! One tab of each address stays: the one in front, else an Essential or a
//! pinned tab, else the most recently used. Only open tabs are ever closed,
//! and a page that is busy or would lose something typed stays too: a live
//! one is asked first, the way it is before it is put to sleep.

use super::*;
use std::collections::HashMap;

/// A clean-up waiting for live pages to say whether closing loses anything.
pub(super) struct DuplicateSweep {
    space: SpaceId,
    waiting: HashMap<ItemId, DiscardProbeId>,
    closed: usize,
    kept: usize,
    deadline: std::time::Instant,
}

impl Shell {
    /// The open tabs of `space` that repeat the address of a tab that stays.
    fn repeated_tabs(&self, space: SpaceId) -> Vec<ItemId> {
        let active = self
            .windows
            .focused()
            .filter(|window| window.space == space)
            .and_then(|window| window.active);
        let mut by_address: HashMap<&str, Vec<ItemId>> = HashMap::new();
        let tabs = self.keyboard_tabs(space);
        for id in &tabs {
            if let Some(url) = self
                .items
                .tab(*id)
                .filter(|tab| tab.content == aven_core::item::TabContent::Web)
                .and_then(|tab| tab.url.as_ref())
            {
                by_address.entry(url.as_str()).or_default().push(*id);
            }
        }
        let open = |id: ItemId| {
            self.items.get(id).is_some_and(|item| {
                matches!(
                    item.placement,
                    Placement::Space {
                        section: SpaceSection::Today,
                        ..
                    }
                )
            })
        };
        let mut repeated = std::collections::HashSet::new();
        for group in by_address.values().filter(|group| group.len() > 1) {
            let stays = active
                .filter(|active| group.contains(active))
                .or_else(|| group.iter().copied().find(|id| !open(*id)))
                .or_else(|| {
                    // The first of them when none was ever used.
                    group.iter().rev().copied().max_by_key(|id| {
                        (
                            self.residency.last_focus.get(id).copied(),
                            self.items.tab(*id).and_then(|tab| tab.last_active_ms),
                        )
                    })
                });
            repeated.extend(
                group
                    .iter()
                    .copied()
                    .filter(|id| Some(*id) != stays && open(*id)),
            );
        }
        tabs.into_iter()
            .filter(|id| repeated.contains(id))
            .collect()
    }

    /// Whether a repeated tab is in use whatever its page says: on screen,
    /// heard, capturing, loading or waiting for an answer.
    fn repeated_tab_in_use(&self, id: ItemId) -> bool {
        self.keeps_running(id)
            || self
                .windows
                .focused()
                .and_then(|window| window.splits.as_ref())
                .is_some_and(|split| split.contains(id))
            || self.work_pane.as_ref().is_some_and(|pane| pane.tab == id)
            || self.items.pending_navigation_request(id).is_some()
            || self
                .items
                .tab(id)
                .is_none_or(|tab| tab.loading || tab.page_request.is_some())
    }

    pub(super) fn operation_close_duplicates(&mut self) -> OperationDisposition {
        let Some(space) = self.windows.focused().map(|window| window.space) else {
            return operation_result(OperationOutcome::Rejected, OperationReason::NoFocusedWindow);
        };
        let now = std::time::Instant::now();
        if self
            .duplicates
            .as_ref()
            .is_some_and(|sweep| sweep.deadline > now)
        {
            return operation_result(OperationOutcome::NoOp, OperationReason::StateUnchanged);
        }
        let deadline = now + self.residency.discard_probe_timeout;
        let mut sweep = DuplicateSweep {
            space,
            waiting: HashMap::new(),
            closed: 0,
            kept: 0,
            deadline,
        };
        let mut native = NativeWork::default();
        let mut ask = Vec::new();
        for id in self.repeated_tabs(space) {
            if self.repeated_tab_in_use(id) {
                sweep.kept += 1;
            } else if !self.items.tab(id).is_some_and(TabState::has_view)
                // The engine has just found this one safe to let go.
                || matches!(
                    self.residency.discard_probes.get(&id),
                    Some(PendingDiscardProbe::Closing { .. })
                )
            {
                native.merge(self.close(id));
                sweep.closed += 1;
            } else {
                ask.push(id);
            }
        }
        for id in ask {
            match self.ask_repeated_tab(id, deadline) {
                Some(probe) => {
                    sweep.waiting.insert(id, probe);
                }
                None => sweep.kept += 1,
            }
        }
        let pending = !sweep.waiting.is_empty();
        let idle = sweep.closed == 0 && !pending;
        self.duplicates = Some(sweep);
        self.settle_duplicates();
        if pending {
            operation_result(
                OperationOutcome::Deferred,
                OperationReason::NativeWorkPending,
            )
        } else if idle {
            operation_result(OperationOutcome::NoOp, OperationReason::StateUnchanged)
        } else {
            mutation_result(native)
        }
    }

    /// Asks a live page, woken first, whether closing it would lose anything.
    fn ask_repeated_tab(
        &mut self,
        id: ItemId,
        deadline: std::time::Instant,
    ) -> Option<DiscardProbeId> {
        self.cancel_discard_probe(id);
        let probe = self.next_discard_probe()?;
        self.wake_for_probe(id);
        if !self.engine.probe_discard_safety(id, probe) {
            return None;
        }
        if let Some(queue) = &self.self_queue {
            queue.schedule_discard_probe(id, probe, deadline);
        }
        Some(probe)
    }

    /// Whether a clean-up is waiting for this page's answer, so that putting
    /// it to sleep does not ask it at the same time.
    pub(super) fn duplicate_asked(&self, id: ItemId) -> bool {
        self.duplicates
            .as_ref()
            .is_some_and(|sweep| sweep.waiting.contains_key(&id))
    }

    /// Takes a page's answer, or its silence, when a clean-up asked for it.
    pub(super) fn duplicate_answered(
        &mut self,
        id: ItemId,
        probe: DiscardProbeId,
        safe: bool,
    ) -> bool {
        let Some(sweep) = self
            .duplicates
            .as_mut()
            .filter(|sweep| sweep.waiting.get(&id) == Some(&probe))
        else {
            return false;
        };
        sweep.waiting.remove(&id);
        let space = sweep.space;
        if let Some(queue) = &self.self_queue {
            queue.cancel_discard_probe(id);
        }
        // Everything may have changed while the page was asked.
        let close = safe
            && self.item_in_focused_scope(id)
            && self.repeated_tabs(space).contains(&id)
            && !self.repeated_tab_in_use(id);
        if close {
            let _ = self.close(id);
        }
        if let Some(sweep) = self.duplicates.as_mut() {
            if close {
                sweep.closed += 1;
            } else {
                sweep.kept += 1;
            }
        }
        self.settle_duplicates();
        true
    }

    /// Tells the person how it went once every page has answered.
    fn settle_duplicates(&mut self) {
        let Some(sweep) = self.duplicates.take_if(|sweep| sweep.waiting.is_empty()) else {
            return;
        };
        (self.emit)(Projection::UiCommand(format!(
            "tabs.duplicates={}/{}",
            sweep.closed, sweep.kept
        )));
    }
}
