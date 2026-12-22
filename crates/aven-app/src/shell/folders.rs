//! Folders among a space's tabs: making, naming, folding, filling and
//! emptying them. A folder holds web pages only and never another folder.

use super::*;
use crate::FolderCommand;
use std::collections::HashSet;

/// Which folders are folded. A setting of its own rather than a part of the
/// session: a session that says something new could not be read back by the
/// release before.
const COLLAPSED_SETTING: &str = "tabs.collapsed-folders";
const MAX_COLLAPSED: usize = 1024;

#[derive(Default)]
pub(super) struct FolderState {
    collapsed: HashSet<ItemId>,
}

fn rejected(reason: OperationReason) -> OperationDisposition {
    operation_result(OperationOutcome::Rejected, reason)
}

fn unchanged() -> OperationDisposition {
    operation_result(OperationOutcome::NoOp, OperationReason::StateUnchanged)
}

impl Shell {
    pub(super) fn load_collapsed_folders(&mut self) {
        let saved = self.store.app_setting(COLLAPSED_SETTING);
        self.folders.collapsed = saved
            .as_deref()
            .unwrap_or_default()
            .split(',')
            .take(MAX_COLLAPSED)
            .filter_map(ItemId::parse)
            .filter(|id| self.items.is_folder(*id))
            .collect();
    }

    /// The private window's folders are remembered only while it lasts.
    fn save_collapsed_folders(&mut self) {
        let items = &self.items;
        self.folders.collapsed.retain(|id| items.is_folder(*id));
        let mut kept: Vec<String> = self
            .folders
            .collapsed
            .iter()
            .filter(|id| {
                self.profile_of_item(**id)
                    .is_some_and(|profile| !self.incognito_profile(profile))
            })
            .take(MAX_COLLAPSED)
            .map(ToString::to_string)
            .collect();
        kept.sort_unstable();
        // A write the store turns away costs only how a folder looks after a
        // restart; the window already shows it as asked.
        let _ = self
            .store
            .set_app_setting(COLLAPSED_SETTING.into(), kept.join(","));
    }

    pub(super) fn folder_collapsed(&self, id: ItemId) -> bool {
        self.folders.collapsed.contains(&id)
    }

    fn folder_in_focused_scope(&self, id: ItemId) -> bool {
        let Some(window) = self.windows.focused() else {
            return false;
        };
        self.items.is_folder(id)
            && !self.profile_deletion_quarantines(window.profile)
            && self.items.get(id).is_some_and(|item| {
                matches!(item.placement, Placement::Space { space, .. } if space == window.space)
            })
    }

    /// Whether a row of the sidebar, a tab or a folder, is of the space shown.
    pub(super) fn row_in_focused_scope(&self, id: ItemId) -> bool {
        self.item_in_focused_scope(id) || self.folder_in_focused_scope(id)
    }

    /// The tabs a folder holds, in order.
    pub(super) fn folder_tabs(&self, folder: ItemId) -> Vec<ItemId> {
        let mut found = Vec::new();
        let mut pending = vec![folder];
        while let Some(id) = pending.pop() {
            if self.items.tab(id).is_some() {
                found.push(id);
            } else {
                pending.extend(self.items.children(id).iter().rev().copied());
            }
        }
        found
    }

    /// The folder a tab is in, and the tab after it there.
    pub(super) fn folder_slot(&self, tab: ItemId) -> Option<(ItemId, Option<ItemId>)> {
        let folder = self.items.get(tab)?.parent?;
        let siblings = self.items.children(folder);
        let at = siblings.iter().position(|id| *id == tab)?;
        Some((folder, siblings.get(at + 1).copied()))
    }

    pub(super) fn operation_folder(&mut self, command: FolderCommand) -> OperationDisposition {
        if !self.bootstrapped {
            return rejected(OperationReason::NoFocusedWindow);
        }
        let named = match &command {
            FolderCommand::Create { tab, .. }
            | FolderCommand::AddTab { tab, .. }
            | FolderCommand::TakeOut(tab) => self.item_in_focused_scope(*tab),
            FolderCommand::Rename { id, .. }
            | FolderCommand::SetCollapsed { id, .. }
            | FolderCommand::Step { id, .. }
            | FolderCommand::Dissolve(id)
            | FolderCommand::Close(id) => self.folder_in_focused_scope(*id),
        };
        if !named {
            return rejected(OperationReason::InvalidScope);
        }
        match command {
            FolderCommand::Create { tab, name } => self.create_folder(tab, &name),
            FolderCommand::Rename { id, name } => {
                if aven_core::items::folder_name(&name).is_none() {
                    return rejected(OperationReason::InvalidInput);
                }
                if !self.items.rename_folder(id, &name) {
                    return unchanged();
                }
                mutation_result(self.commit(Vec::new()))
            }
            FolderCommand::SetCollapsed { id, collapsed } => {
                let changed = if collapsed {
                    self.folders.collapsed.insert(id)
                } else {
                    self.folders.collapsed.remove(&id)
                };
                if !changed {
                    return unchanged();
                }
                self.save_collapsed_folders();
                self.project_items();
                operation_result(OperationOutcome::Applied, OperationReason::MutationApplied)
            }
            FolderCommand::AddTab {
                tab,
                folder,
                before,
            } => {
                if !self.folder_in_focused_scope(folder) {
                    return rejected(OperationReason::InvalidScope);
                }
                if !self.items.move_tab_to_folder(tab, folder, before) {
                    return rejected(OperationReason::InvalidInput);
                }
                mutation_result(self.commit(Vec::new()))
            }
            FolderCommand::TakeOut(tab) => {
                let Some((folder, _)) = self.folder_slot(tab) else {
                    return unchanged();
                };
                let Some(placement) = self.items.get(tab).map(|item| item.placement) else {
                    return rejected(OperationReason::InvalidScope);
                };
                let folder = self.items.root_of(folder);
                let roots = self.items.roots(placement);
                let after = roots
                    .iter()
                    .position(|id| *id == folder)
                    .and_then(|at| roots.get(at + 1))
                    .copied();
                if !self.items.move_tab_to_root(tab, placement, after) {
                    return rejected(OperationReason::InvalidInput);
                }
                mutation_result(self.commit(Vec::new()))
            }
            FolderCommand::Step { id, down } => {
                if !self.items.step_folder(id, down) {
                    return unchanged();
                }
                mutation_result(self.commit(Vec::new()))
            }
            FolderCommand::Dissolve(id) => {
                if !self.items.dissolve_folder(id) {
                    return rejected(OperationReason::InvalidScope);
                }
                self.forget_folder(id);
                mutation_result(self.commit(Vec::new()))
            }
            FolderCommand::Close(id) => self.close_folder(id),
        }
    }

    fn create_folder(&mut self, tab: ItemId, name: &str) -> OperationDisposition {
        if aven_core::items::folder_name(name).is_none() {
            return rejected(OperationReason::InvalidInput);
        }
        let made = (0..8)
            .map(|_| ItemId::generate())
            .find(|id| self.items.get(*id).is_none())
            .is_some_and(|id| self.items.folder_around(id, tab, name));
        if !made {
            return rejected(OperationReason::InvalidInput);
        }
        mutation_result(self.commit(Vec::new()))
    }

    fn forget_folder(&mut self, id: ItemId) {
        if self.folders.collapsed.remove(&id) {
            self.save_collapsed_folders();
        }
    }

    /// Closes a folder and its tabs, which can each be reopened.
    fn close_folder(&mut self, folder: ItemId) -> OperationDisposition {
        let Some((profile, space, active)) = self
            .windows
            .focused()
            .map(|window| (window.profile, window.space, window.active))
        else {
            return rejected(OperationReason::NoFocusedWindow);
        };
        let closing = self.folder_tabs(folder);
        let mut native = NativeWork::default();
        // Hand the window over once, so that closing the tab in front never
        // wakes the others of the folder in turn on its way out. The private
        // window has nothing to hand it to when these are its last tabs: it
        // ends with them.
        if active.is_some_and(|active| closing.contains(&active)) {
            let stays = self
                .successor_pool(profile, space, None)
                .into_iter()
                .filter(|id| !closing.contains(id))
                .max_by_key(|id| self.residency.last_focus.get(id).copied());
            let effects = match stays {
                Some(stays) => self.focus_tab(stays),
                None if self.incognito_profile(profile) => Vec::new(),
                None => self.open_tab(),
            };
            native.merge(self.commit(effects));
        }
        for tab in closing {
            native.merge(self.close(tab));
        }
        let effects = self.items.remove(folder);
        self.forget_folder(folder);
        native.merge(self.commit(effects));
        mutation_result(native)
    }
}
