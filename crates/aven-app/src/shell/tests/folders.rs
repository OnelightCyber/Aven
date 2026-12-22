use super::*;
use crate::{FolderCommand, SpaceCommand};
use aven_core::spaces::SpaceLook;

fn browsed_with(store: Arc<FakeStore>) -> (Shell, Arc<FakeEngine>, Screen) {
    let (mut shell, engine, screen) = setup_with(store);
    shell.handle(Command::Bootstrap);
    (shell, engine, screen)
}

fn folder_op(shell: &mut Shell, command: FolderCommand) -> OperationDisposition {
    shell.handle_operation(Command::Folder(Box::new(command)))
}

/// Opens a page in a tab of its own; the first one takes the New Tab.
fn page(shell: &mut Shell, screen: &Screen, host: &str) -> ItemId {
    if last(screen).tabs.iter().any(|tab| tab.url.is_some()) {
        shell.handle(Command::Open);
    }
    let id = active_id(screen);
    navigate_and_commit(shell, id, host);
    id
}

fn folder(shell: &mut Shell, tab: ItemId, name: &str) -> ItemId {
    let made = folder_op(
        shell,
        FolderCommand::Create {
            tab,
            name: name.into(),
        },
    );
    assert_ne!(made.outcome, OperationOutcome::Rejected);
    shell.items.get(tab).unwrap().parent.unwrap()
}

/// The open tabs as the sidebar reads them: a folder's name before its tabs,
/// which stand indented.
fn rows(shell: &Shell, screen: &Screen) -> Vec<String> {
    last(screen)
        .nodes
        .iter()
        .filter(|node| node.section == SidebarSectionView::Today)
        .map(|node| match &node.kind {
            SidebarNodeKindView::Folder { name, collapsed } => {
                format!("{name}{}", if *collapsed { " (folded)" } else { "" })
            }
            SidebarNodeKindView::Tab { tab_id } => {
                let id = ItemId::parse(tab_id).unwrap();
                let url = shell.items.tab(id).unwrap().url.clone();
                let host = url.map_or("new tab".into(), |url| url.host_str().unwrap().to_owned());
                let host = host.trim_end_matches(".example").to_owned();
                match node.parent_id {
                    Some(_) => format!("  {host}"),
                    None => host,
                }
            }
        })
        .collect()
}

#[test]
fn a_folder_is_made_filled_emptied_and_deleted_without_losing_a_tab() {
    let (mut shell, _engine, screen) = browsed_with(Arc::default());
    let a = page(&mut shell, &screen, "a.example");
    let b = page(&mut shell, &screen, "b.example");
    let c = page(&mut shell, &screen, "c.example");
    let trip = folder(&mut shell, b, " Trip ");
    assert_eq!(rows(&shell, &screen), ["a", "Trip", "  b", "c"]);

    let into = |tab, before| FolderCommand::AddTab {
        tab,
        folder: trip,
        before,
    };
    folder_op(&mut shell, into(c, None));
    folder_op(&mut shell, into(a, Some(c)));
    assert_eq!(rows(&shell, &screen), ["Trip", "  b", "  a", "  c"]);
    assert_eq!(active_id(&screen), c, "nothing changes which page is shown");

    folder_op(&mut shell, FolderCommand::TakeOut(a));
    assert_eq!(rows(&shell, &screen), ["Trip", "  b", "  c", "a"]);
    folder_op(
        &mut shell,
        FolderCommand::Step {
            id: trip,
            down: true,
        },
    );
    assert_eq!(rows(&shell, &screen), ["a", "Trip", "  b", "  c"]);
    // A drag may let a tab go right before a folder.
    shell.handle(Command::SetTabEssential {
        id: c,
        essential: false,
        before: Some(trip),
    });
    assert_eq!(rows(&shell, &screen), ["a", "c", "Trip", "  b"]);

    folder_op(
        &mut shell,
        FolderCommand::Rename {
            id: trip,
            name: "Holiday".into(),
        },
    );
    assert_eq!(rows(&shell, &screen), ["a", "c", "Holiday", "  b"]);
    folder_op(&mut shell, FolderCommand::Dissolve(trip));
    assert_eq!(rows(&shell, &screen), ["a", "c", "b"]);
}

#[test]
fn folder_commands_are_refused_outside_the_space_shown_and_without_a_name() {
    let (mut shell, _engine, screen) = browsed_with(Arc::default());
    let a = page(&mut shell, &screen, "a.example");
    let there = folder(&mut shell, a, "There");
    let created = shell.handle_operation(Command::Space(Box::new(SpaceCommand::Create {
        name: "Studio".into(),
        look: SpaceLook::default(),
    })));
    assert_ne!(created.outcome, OperationOutcome::Rejected);
    let here = page(&mut shell, &screen, "here.example");
    let missing = ItemId::from(u128::MAX);
    for command in [
        FolderCommand::Create {
            tab: a,
            name: "F".into(),
        },
        FolderCommand::Create {
            tab: here,
            name: "  ".into(),
        },
        FolderCommand::Rename {
            id: there,
            name: "F".into(),
        },
        FolderCommand::Rename {
            id: here,
            name: "F".into(),
        },
        FolderCommand::SetCollapsed {
            id: there,
            collapsed: true,
        },
        FolderCommand::AddTab {
            tab: here,
            folder: there,
            before: None,
        },
        FolderCommand::AddTab {
            tab: here,
            folder: here,
            before: None,
        },
        FolderCommand::TakeOut(a),
        FolderCommand::Step {
            id: there,
            down: true,
        },
        FolderCommand::Dissolve(there),
        FolderCommand::Close(there),
        FolderCommand::Close(missing),
    ] {
        let refused = folder_op(&mut shell, command.clone());
        assert_eq!(refused.outcome, OperationOutcome::Rejected, "{command:?}");
    }
    assert_eq!(shell.items.children(there), [a]);
    assert!(!shell.folder_collapsed(there));
    let mine = folder(&mut shell, here, "Here");
    let nameless = folder_op(
        &mut shell,
        FolderCommand::Rename {
            id: mine,
            name: "\u{202e}".into(),
        },
    );
    assert_eq!(nameless.outcome, OperationOutcome::Rejected);
    let out = folder_op(&mut shell, FolderCommand::TakeOut(here));
    assert_ne!(out.outcome, OperationOutcome::Rejected);
    let again = folder_op(&mut shell, FolderCommand::TakeOut(here));
    assert_eq!(again.outcome, OperationOutcome::NoOp);
}

#[test]
fn a_folded_folder_stays_folded_across_a_restart_and_the_session_does_not_say_so() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, _engine, screen) = browsed_with(store.clone());
    let a = page(&mut shell, &screen, "a.example");
    let b = page(&mut shell, &screen, "b.example");
    page(&mut shell, &screen, "c.example");
    let trip = folder(&mut shell, a, "Trip");
    let work = folder(&mut shell, b, "Work");
    let folded = folder_op(
        &mut shell,
        FolderCommand::SetCollapsed {
            id: trip,
            collapsed: true,
        },
    );
    assert_eq!(folded.outcome, OperationOutcome::Applied);
    let again = folder_op(
        &mut shell,
        FolderCommand::SetCollapsed {
            id: trip,
            collapsed: true,
        },
    );
    assert_eq!(again.outcome, OperationOutcome::NoOp);
    shell.persist();
    let saved = store.saved.lock().unwrap().clone().unwrap();
    let written = serde_json::to_string(&saved).unwrap();
    assert!(!written.contains("collapsed"), "an older release reads it");

    let restarted = Arc::new(FakeStore::default());
    *restarted.saved.lock().unwrap() = Some(saved);
    let mut settings = store.settings.lock().unwrap().clone();
    // What a setting names that is no folder is passed over.
    settings
        .entry("tabs.collapsed-folders".into())
        .and_modify(|kept| kept.push_str(&format!(",nonsense,{a}")));
    *restarted.settings.lock().unwrap() = settings;
    let (mut shell, _engine, screen) = browsed_with(restarted.clone());
    assert_eq!(
        rows(&shell, &screen),
        ["Trip (folded)", "  a", "Work", "  b", "c"]
    );
    assert!(!shell.folder_collapsed(a));

    // Forgotten with the folder.
    folder_op(&mut shell, FolderCommand::Dissolve(trip));
    assert_eq!(
        restarted.settings.lock().unwrap()["tabs.collapsed-folders"],
        ""
    );
    assert!(shell.items.is_folder(work));
}

#[test]
fn stepping_through_tabs_passes_over_a_folded_folder_but_not_the_tab_in_front() {
    let (mut shell, _engine, screen) = browsed_with(Arc::default());
    let a = page(&mut shell, &screen, "a.example");
    let b = page(&mut shell, &screen, "b.example");
    let c = page(&mut shell, &screen, "c.example");
    let d = page(&mut shell, &screen, "d.example");
    let trip = folder(&mut shell, b, "Trip");
    folder_op(
        &mut shell,
        FolderCommand::AddTab {
            tab: c,
            folder: trip,
            before: None,
        },
    );
    shell.handle(Command::Activate(a));
    shell.handle(Command::Run("tab.next".into()));
    assert_eq!(active_id(&screen), b, "an open folder is walked through");
    folder_op(
        &mut shell,
        FolderCommand::SetCollapsed {
            id: trip,
            collapsed: true,
        },
    );
    // From inside: on to what the sidebar shows next, then past the folder.
    shell.handle(Command::Run("tab.next".into()));
    assert_eq!(active_id(&screen), d);
    shell.handle(Command::Run("tab.previous".into()));
    assert_eq!(active_id(&screen), a);
    // Closing does not bring a folded page to the front either.
    shell.handle(Command::Close(a));
    assert_eq!(active_id(&screen), d);
    // It can still be chosen by name.
    shell.handle(Command::Activate(c));
    assert_eq!(active_id(&screen), c);
}

#[test]
fn closing_a_folder_closes_its_tabs_once_and_each_can_come_back() {
    let (mut shell, engine, screen) = browsed_with(Arc::default());
    let a = page(&mut shell, &screen, "a.example");
    let b = page(&mut shell, &screen, "b.example");
    let c = page(&mut shell, &screen, "c.example");
    let trip = folder(&mut shell, b, "Trip");
    folder_op(
        &mut shell,
        FolderCommand::AddTab {
            tab: c,
            folder: trip,
            before: None,
        },
    );
    assert_eq!(active_id(&screen), c);
    let closed = folder_op(&mut shell, FolderCommand::Close(trip));
    assert_ne!(closed.outcome, OperationOutcome::Rejected);
    assert_eq!(rows(&shell, &screen), ["a"]);
    assert_eq!(active_id(&screen), a);
    for id in [b, c] {
        assert!(engine.calls().contains(&format!("close {id}")));
    }
    shell.handle(Command::Run("tab.reopen".into()));
    shell.handle(Command::Run("tab.reopen".into()));
    let mut back = rows(&shell, &screen);
    back.sort();
    assert_eq!(back, ["a", "b", "c"]);
}

#[test]
fn closing_a_folder_that_holds_every_tab_leaves_a_new_one() {
    let (mut shell, _engine, screen) = browsed_with(Arc::default());
    let a = page(&mut shell, &screen, "a.example");
    let trip = folder(&mut shell, a, "Trip");
    folder_op(&mut shell, FolderCommand::Close(trip));
    assert_eq!(rows(&shell, &screen), ["new tab"]);
    assert!(shell.items.get(trip).is_none());
}

#[test]
fn a_tab_closed_in_a_folder_reopens_where_it_was_in_it() {
    let (mut shell, _engine, screen) = browsed_with(Arc::default());
    page(&mut shell, &screen, "a.example");
    let b = page(&mut shell, &screen, "b.example");
    let c = page(&mut shell, &screen, "c.example");
    let trip = folder(&mut shell, b, "Trip");
    folder_op(
        &mut shell,
        FolderCommand::AddTab {
            tab: c,
            folder: trip,
            before: None,
        },
    );
    shell.handle(Command::Close(b));
    assert_eq!(rows(&shell, &screen), ["a", "Trip", "  c"]);
    shell.handle(Command::Run("tab.reopen".into()));
    assert_eq!(rows(&shell, &screen), ["a", "Trip", "  b", "  c"]);
    // Without its folder it stands among the open tabs again.
    shell.handle(Command::Close(active_id(&screen)));
    folder_op(&mut shell, FolderCommand::Dissolve(trip));
    shell.handle(Command::Run("tab.reopen".into()));
    assert_eq!(rows(&shell, &screen), ["a", "c", "b"]);
}

#[test]
fn a_copy_stays_in_the_folder_and_a_new_tab_opens_after_it() {
    let store = Arc::new(FakeStore::default());
    store
        .settings
        .lock()
        .unwrap()
        .insert("tabs.new-position".into(), "after-current".into());
    let (mut shell, _engine, screen) = browsed_with(store);
    let a = page(&mut shell, &screen, "a.example");
    page(&mut shell, &screen, "b.example");
    folder(&mut shell, a, "Trip");
    shell.handle(Command::TabAction {
        id: a,
        action: crate::TabAction::Duplicate,
    });
    let copy = active_id(&screen);
    navigate_and_commit(&mut shell, copy, "copy.example");
    assert_eq!(rows(&shell, &screen), ["Trip", "  a", "  copy", "b"]);
    shell.handle(Command::Activate(a));
    shell.handle(Command::Open);
    assert_eq!(
        rows(&shell, &screen),
        ["Trip", "  a", "  copy", "new tab", "b"]
    );
}

#[test]
fn tabs_in_a_folder_are_never_archived_and_sleep_like_any_other() {
    let (mut shell, engine, screen) = browsed_with(Arc::default());
    let kept = page(&mut shell, &screen, "kept.example");
    let loose = page(&mut shell, &screen, "loose.example");
    page(&mut shell, &screen, "front.example");
    folder(&mut shell, kept, "Trip");
    let long_ago = crate::shell::tabs::unix_millis().unwrap() - 8 * 24 * 60 * 60 * 1000;
    for id in [kept, loose] {
        shell.items.set_last_active(id, long_ago);
    }
    shell.handle(Command::SetAppSetting {
        key: "tabs.archive".into(),
        value: "7d".into(),
    });
    shell.handle(Command::Tick);
    assert!(shell.items.tab(loose).is_none());
    assert!(shell.items.tab(kept).is_some());

    shell.sleep_tab_now(kept);
    assert!(engine
        .calls()
        .iter()
        .any(|call| call.starts_with(&format!("probe-discard {kept} "))));
}

#[test]
fn deleting_a_space_closes_the_tabs_of_its_folders() {
    let (mut shell, engine, screen) = browsed_with(Arc::default());
    let home = shell.windows.focused().unwrap().space;
    let a = page(&mut shell, &screen, "a.example");
    let trip = folder(&mut shell, a, "Trip");
    shell.handle(Command::Space(Box::new(SpaceCommand::Create {
        name: "Studio".into(),
        look: SpaceLook::default(),
    })));
    shell.handle(Command::Space(Box::new(SpaceCommand::Delete(home))));
    assert!(shell.items.get(trip).is_none() && shell.items.get(a).is_none());
    assert!(engine.calls().contains(&format!("close {a}")));
}

#[test]
fn the_private_window_has_folders_that_leave_no_trace() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, _engine, screen) = browsed_with(store.clone());
    page(&mut shell, &screen, "regular.example");
    shell.handle(Command::Run("window.newPrivate".into()));
    let secret = active_id(&screen);
    navigate_and_commit(&mut shell, secret, "secret.example");
    let hidden = folder(&mut shell, secret, "Hidden");
    folder_op(
        &mut shell,
        FolderCommand::SetCollapsed {
            id: hidden,
            collapsed: true,
        },
    );
    assert_eq!(rows(&shell, &screen), ["Hidden (folded)", "  secret"]);
    let kept = store.settings.lock().unwrap()["tabs.collapsed-folders"].clone();
    assert_eq!(kept, "");

    // The session ends with its last tab, folder or not.
    folder_op(&mut shell, FolderCommand::Close(hidden));
    assert!(shell.private.is_none());
    assert!(shell.items.get(hidden).is_none());
    assert_eq!(rows(&shell, &screen), ["regular"]);
}
