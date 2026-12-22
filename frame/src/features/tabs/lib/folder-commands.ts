import * as m from "$shared/i18n/messages";
import { tabs } from "$domain/tabs";
import * as notices from "$session/notice.svelte";
import { expandBriefly } from "$session/sidebar-mode.svelte";
import * as naming from "./folder-naming.svelte";

const settled = (result: { outcome: string }) =>
  result.outcome !== "failed" && result.outcome !== "rejected";

async function tell(change: ReturnType<typeof tabs.renameFolder>) {
  if (!settled(await change)) notices.show(m.folder_change_failed());
}

/** Puts a tab in a new folder and offers the folder's name to be typed over. */
async function newFolder(tab: string | null) {
  if (tab === null) return;
  const was = tabs.folderOf(tab);
  if (!settled(await tabs.createFolder(tab, m.folder_default_name()))) {
    notices.show(m.folder_change_failed());
    return;
  }
  // The rail has no room for a folder: the column opens to name it.
  naming.nameNew(tab, was, expandBriefly());
}

function duplicatesClosed(result: string) {
  const [closed = 0, kept = 0] = result.split("/").map(Number);
  if (closed > 0 && kept > 0)
    notices.show(m.duplicates_closed_some({ count: closed, kept }), "data");
  else if (closed > 0) notices.show(m.duplicates_closed({ count: closed }), "data");
  else if (kept > 0) notices.show(m.duplicates_kept({ count: kept }), "data");
  else notices.show(m.duplicates_none(), "data");
}

function folderMenu(action: string) {
  const id = tabs.takeMenuFolder();
  if (id === null) return;
  if (action === "rename") naming.rename(id);
  if (action === "fold") void tell(tabs.foldFolder(id, true));
  if (action === "unfold") void tell(tabs.foldFolder(id, false));
  if (action === "up") void tell(tabs.stepFolder(id, false));
  if (action === "down") void tell(tabs.stepFolder(id, true));
  if (action === "delete") void tell(tabs.deleteFolder(id, false));
  if (action === "close") void tell(tabs.deleteFolder(id, true));
}

const MENU = "folder.menu.";
const DUPLICATES = "tabs.duplicates=";

/** What the native menus and keys ask of the folders and repeated tabs. */
export function run(command: string) {
  if (command === "tab.newFolder") void newFolder(tabs.activeId());
  if (command === "tab.menu.newFolder") void newFolder(tabs.takeMenuTarget());
  if (command.startsWith(MENU)) folderMenu(command.slice(MENU.length));
  if (command.startsWith(DUPLICATES)) duplicatesClosed(command.slice(DUPLICATES.length));
}
