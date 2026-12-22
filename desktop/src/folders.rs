//! Folders among a space's tabs, as the sidebar and the native menus ask for
//! them. The shell owns the folders and checks every request again; what the
//! sidebar passes for a menu only names what to offer.

use aven_app::{Command, FolderCommand, Handle};
use aven_core::ids::ItemId;
use aven_ipc::OperationAdmission;
use tauri::menu::{IsMenuItem, Menu, MenuItemBuilder, PredefinedMenuItem, Submenu, SubmenuBuilder};
use tauri::{AppHandle, Manager, State, WebviewWindow};

use super::menu_text;

/// The tab menu's action that puts its tab in the folder it names.
pub(crate) const TAB_MENU_INTO: &str = "folder=";
/// More folders than a menu can show without scrolling off a small screen.
const MENU_FOLDERS: usize = 30;
const MAX_NAME_BYTES: usize = 1024;

/// What the folder menu does; the sidebar holds the folder it opened on and
/// applies the choice through the same calls its keys make.
const MENU_ACTION_IDS: [&str; 7] = [
    "foldermenu.rename",
    "foldermenu.fold",
    "foldermenu.unfold",
    "foldermenu.up",
    "foldermenu.down",
    "foldermenu.delete",
    "foldermenu.close",
];

/// A folder a tab could go to, as the sidebar shows it.
#[derive(Clone, Debug, serde::Deserialize, specta::Type)]
pub struct TabMenuFolder {
    id: String,
    name: String,
}

/// What the folder menu can offer for the folder it opens on.
#[derive(Clone, Copy, Debug, serde::Deserialize, specta::Type)]
pub struct FolderMenuContext {
    collapsed: bool,
    /// It has a row before it to move past.
    up: bool,
    /// It has a row after it to move past.
    down: bool,
    /// It holds no tab to close.
    empty: bool,
}

fn item_of(value: &str) -> Option<ItemId> {
    (value.len() <= super::MAX_ITEM_ID_BYTES)
        .then(|| ItemId::parse(value))
        .flatten()
}

fn dispatch(
    caller: &WebviewWindow,
    shell: &Handle,
    name: &str,
    command: Option<FolderCommand>,
) -> OperationAdmission {
    if !super::authorize(caller, super::CallerPolicy::Main, name)
        || super::shutdown_started(caller.app_handle())
    {
        return super::rejected_operation();
    }
    match command {
        Some(command) => super::dispatch_operation(
            caller.app_handle(),
            shell,
            Command::Folder(Box::new(command)),
        ),
        None => super::rejected_operation(),
    }
}

/// Puts a tab in a new folder that takes its place in the list.
#[tauri::command]
#[specta::specta]
pub(crate) fn folders_create(
    caller: WebviewWindow,
    shell: State<'_, Handle>,
    tab: String,
    name: String,
) -> OperationAdmission {
    let command = item_of(&tab)
        .filter(|_| name.len() <= MAX_NAME_BYTES)
        .map(|tab| FolderCommand::Create { tab, name });
    dispatch(&caller, &shell, "folders_create", command)
}

#[tauri::command]
#[specta::specta]
pub(crate) fn folders_rename(
    caller: WebviewWindow,
    shell: State<'_, Handle>,
    id: String,
    name: String,
) -> OperationAdmission {
    let command = item_of(&id)
        .filter(|_| name.len() <= MAX_NAME_BYTES)
        .map(|id| FolderCommand::Rename { id, name });
    dispatch(&caller, &shell, "folders_rename", command)
}

/// Folds a folder's tabs away, or shows them again.
#[tauri::command]
#[specta::specta]
pub(crate) fn folders_set_collapsed(
    caller: WebviewWindow,
    shell: State<'_, Handle>,
    id: String,
    collapsed: bool,
) -> OperationAdmission {
    let command = item_of(&id).map(|id| FolderCommand::SetCollapsed { id, collapsed });
    dispatch(&caller, &shell, "folders_set_collapsed", command)
}

/// Puts a tab into a folder, before one of the folder's tabs or last.
#[tauri::command]
#[specta::specta]
pub(crate) fn folders_add_tab(
    caller: WebviewWindow,
    shell: State<'_, Handle>,
    tab: String,
    folder: String,
    before: Option<String>,
) -> OperationAdmission {
    let command = (|| {
        Some(FolderCommand::AddTab {
            tab: item_of(&tab)?,
            folder: item_of(&folder)?,
            before: match before {
                Some(before) => Some(item_of(&before)?),
                None => None,
            },
        })
    })();
    dispatch(&caller, &shell, "folders_add_tab", command)
}

/// Moves a folder one row up or down.
#[tauri::command]
#[specta::specta]
pub(crate) fn folders_step(
    caller: WebviewWindow,
    shell: State<'_, Handle>,
    id: String,
    down: bool,
) -> OperationAdmission {
    let command = item_of(&id).map(|id| FolderCommand::Step { id, down });
    dispatch(&caller, &shell, "folders_step", command)
}

/// Deletes a folder. Its tabs stay in its place unless `close_tabs`.
#[tauri::command]
#[specta::specta]
pub(crate) fn folders_delete(
    caller: WebviewWindow,
    shell: State<'_, Handle>,
    id: String,
    close_tabs: bool,
) -> OperationAdmission {
    let command = item_of(&id).map(|id| {
        if close_tabs {
            FolderCommand::Close(id)
        } else {
            FolderCommand::Dissolve(id)
        }
    });
    dispatch(&caller, &shell, "folders_delete", command)
}

#[tauri::command]
#[specta::specta]
pub(crate) fn folder_menu_popup(
    caller: WebviewWindow,
    app: AppHandle,
    x: f64,
    y: f64,
    context: FolderMenuContext,
) -> bool {
    if !super::authorize(&caller, super::CallerPolicy::Main, "folder_menu_popup") {
        return false;
    }
    let (Ok(size), Ok(scale)) = (caller.inner_size(), caller.scale_factor()) else {
        return false;
    };
    if !scale.is_finite() || scale <= 0.0 {
        return false;
    }
    let Some(anchor) = super::menu_popup_anchor(
        x,
        y,
        f64::from(size.width) / scale,
        f64::from(size.height) / scale,
    ) else {
        return false;
    };
    let Ok(menu) = build_menu(&app, context) else {
        return false;
    };
    caller.popup_menu_at(&menu, anchor).is_ok()
}

fn build_menu(handle: &AppHandle, context: FolderMenuContext) -> tauri::Result<Menu<tauri::Wry>> {
    let item = |index: usize, title: &str, enabled: bool| {
        MenuItemBuilder::with_id(MENU_ACTION_IDS[index], menu_text::label(title))
            .enabled(enabled)
            .build(handle)
    };
    let rename = item(0, "Rename", true)?;
    let fold = if context.collapsed {
        item(2, "Show Folder Tabs", true)?
    } else {
        item(1, "Hide Folder Tabs", true)?
    };
    let first = PredefinedMenuItem::separator(handle)?;
    let up = item(3, "Move Up", context.up)?;
    let down = item(4, "Move Down", context.down)?;
    let second = PredefinedMenuItem::separator(handle)?;
    let delete = item(5, "Delete Folder, Keep Tabs", true)?;
    let close = item(6, "Delete Folder and Close Tabs", !context.empty)?;
    Menu::with_items(
        handle,
        &[&rename, &fold, &first, &up, &down, &second, &delete, &close],
    )
}

/// The interface's name for a choice from the folder menu; nothing for an id
/// that is not one.
pub(crate) fn menu_command(id: &str) -> Option<String> {
    MENU_ACTION_IDS
        .contains(&id)
        .then(|| id.replacen("foldermenu.", "folder.menu.", 1))
}

/// Puts the tab a menu was opened on into the folder the action names, or
/// with none takes it out of its own.
pub(crate) fn move_tab(app: &AppHandle, tab: ItemId, folder: Option<&str>) -> OperationAdmission {
    let command = match folder.map(item_of) {
        Some(Some(folder)) => FolderCommand::AddTab {
            tab,
            folder,
            before: None,
        },
        Some(None) => return super::rejected_operation(),
        None => FolderCommand::TakeOut(tab),
    };
    match app.try_state::<Handle>() {
        Some(shell) => super::dispatch_operation(app, &shell, Command::Folder(Box::new(command))),
        None => super::rejected_operation(),
    }
}

/// "Move to Folder ▸" for the tab menu, or nothing when no other folder is
/// there to go to.
pub(crate) fn tab_menu_section(
    handle: &AppHandle,
    prefix: &str,
    folders: &[TabMenuFolder],
) -> tauri::Result<Option<Submenu<tauri::Wry>>> {
    let mut items = Vec::new();
    for (id, name) in offered(folders) {
        items.push(
            MenuItemBuilder::with_id(format!("{prefix}{id}"), super::extension_menu_label(name))
                .build(handle)?,
        );
    }
    if items.is_empty() {
        return Ok(None);
    }
    let refs: Vec<&dyn IsMenuItem<tauri::Wry>> = items
        .iter()
        .map(|item| item as &dyn IsMenuItem<_>)
        .collect();
    SubmenuBuilder::new(handle, menu_text::label("Move to Folder"))
        .items(&refs)
        .build()
        .map(Some)
}

/// The folders of a menu whose id is one, and no more than it can show.
fn offered(folders: &[TabMenuFolder]) -> impl Iterator<Item = (ItemId, &str)> {
    folders
        .iter()
        .filter_map(|folder| Some((item_of(&folder.id)?, folder.name.as_str())))
        .take(MENU_FOLDERS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_menu_relays_only_its_own_choices() {
        for id in MENU_ACTION_IDS {
            let command = menu_command(id).unwrap();
            assert!(command.starts_with("folder.menu."), "{command}");
            assert!(aven_core::commands::get(id).is_none(), "{id}");
        }
        assert_eq!(menu_command("foldermenu.anything"), None);
        assert_eq!(menu_command("tabmenu.close"), None);
    }

    #[test]
    fn a_menu_offers_only_real_folders_and_no_more_than_it_can_show() {
        let folder = |id: String| TabMenuFolder {
            id,
            name: "F".into(),
        };
        let mut folders = vec![folder("nope".into()), folder("9".repeat(4096))];
        assert_eq!(offered(&folders).count(), 0);
        folders.extend((0..100).map(|_| folder(ItemId::generate().to_string())));
        assert_eq!(offered(&folders).count(), MENU_FOLDERS);
    }

    #[test]
    fn folder_commands_come_from_the_window_and_its_menus_alone() {
        let source = include_str!("folders.rs");
        let source = source.split("#[cfg(test)]").next().unwrap();
        let commands = source.split("#[tauri::command]").skip(1);
        for command in commands.map(|rest| rest.split("\n}\n").next().unwrap()) {
            assert!(
                command.contains("dispatch(&caller, &shell, \"folders_")
                    || command.contains("CallerPolicy::Main, \"folder_menu_popup\""),
                "{command}"
            );
        }
    }
}
