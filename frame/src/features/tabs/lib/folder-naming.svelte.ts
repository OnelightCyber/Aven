import { tabs } from "$domain/tabs";

/** The folder whose name is being typed. One just made is known by the tab
 *  it was made around, until the list shows the folder native gave it. */
type Naming = { folder: string } | { tab: string; was: string | null };

let naming = $state.raw<Naming | null>(null);
let release: (() => void) | null = null;

export function isNaming(folder: string): boolean {
  if (naming === null) return false;
  if ("folder" in naming) return naming.folder === folder;
  return folder !== naming.was && tabs.folderOf(naming.tab) === folder;
}

export function rename(folder: string) {
  finish();
  naming = { folder };
}

/** Names the folder that is about to hold `tab`, where it is not in `was`.
 *  `after` puts back a column that was opened only to show it. */
export function nameNew(tab: string, was: string | null, after: () => void) {
  finish();
  naming = { tab, was };
  release = after;
}

export function finish() {
  naming = null;
  const after = release;
  release = null;
  after?.();
}
