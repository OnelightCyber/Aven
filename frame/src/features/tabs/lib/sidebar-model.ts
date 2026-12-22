import type {
  SidebarNodeView,
  SidebarSectionView,
  SplitGroupView,
  TabView,
} from "$shared/ipc/bindings";

export type SidebarFolderEntry = {
  kind: "folder";
  key: string;
  node: SidebarNodeView & { kind: { type: "folder"; name: string; collapsed: boolean } };
  depth: number;
};

export type SidebarTabEntry = {
  kind: "tab";
  key: string;
  node: SidebarNodeView & { kind: { type: "tab"; tab_id: string } };
  tab: TabView;
  depth: number;
};

export type SidebarEntry = SidebarFolderEntry | SidebarTabEntry;

export type SidebarDisplayUnit =
  | SidebarFolderEntry
  | SidebarTabEntry
  | {
      kind: "split";
      key: string;
      tabs: SidebarTabEntry[];
      depth: number;
    };

export type SidebarTree = Record<SidebarSectionView, SidebarEntry[]>;

const EMPTY_TREE = (): SidebarTree => ({
  favorites: [],
  pinned: [],
  today: [],
});

/**
 * Admits Rust's bounded pre-order sidebar records into a renderable tree.
 *
 * Broken parent links and duplicate references are ignored. Any authoritative
 * TabView left without a valid node is appended to Today so the native
 * presentation barrier can still find exactly one row and fail independently
 * on its exact revision checks.
 */
// The last tree's tab entries, so a row whose tab, node and depth are all as
// they were keeps its entry object and the list leaves it alone.
let previousTabEntries = new Map<string, SidebarTabEntry>();

function tabEntry(
  node: SidebarTabEntry["node"],
  tab: TabView,
  depth: number,
  next: Map<string, SidebarTabEntry>,
): SidebarTabEntry {
  const key = `tab:${tab.id}`;
  const previous = previousTabEntries.get(key);
  const entry =
    previous !== undefined &&
    previous.tab === tab &&
    previous.depth === depth &&
    previous.node.id === node.id &&
    previous.node.parent_id === node.parent_id &&
    previous.node.section === node.section
      ? previous
      : { kind: "tab" as const, key, node, tab, depth };
  next.set(key, entry);
  return entry;
}

export function sidebarTree(
  nodes: readonly SidebarNodeView[],
  tabs: readonly TabView[],
): SidebarTree {
  const tree = EMPTY_TREE();
  const entries = new Map<string, SidebarTabEntry>();
  const tabsById = new Map(tabs.map((tab) => [tab.id, tab] as const));
  const admittedTabs = new Set<string>();
  const admittedNodes = new Map<
    string,
    { depth: number; section: SidebarSectionView; folder: boolean }
  >();

  for (const node of nodes) {
    if (admittedNodes.has(node.id)) continue;

    let depth = 0;
    if (node.parent_id !== null) {
      const parent = admittedNodes.get(node.parent_id);
      if (parent === undefined || !parent.folder || parent.section !== node.section) continue;
      depth = parent.depth + 1;
      if (depth > 64) continue;
    }

    if (node.kind.type === "folder") {
      const entry: SidebarFolderEntry = {
        kind: "folder",
        key: `folder:${node.id}`,
        node: node as SidebarFolderEntry["node"],
        depth,
      };
      admittedNodes.set(node.id, { depth, section: node.section, folder: true });
      tree[node.section].push(entry);
      continue;
    }

    const tab = tabsById.get(node.kind.tab_id);
    if (tab === undefined || admittedTabs.has(tab.id)) continue;
    const entry = tabEntry(node as SidebarTabEntry["node"], tab, depth, entries);
    admittedNodes.set(node.id, { depth, section: node.section, folder: false });
    admittedTabs.add(tab.id);
    tree[node.section].push(entry);
  }

  for (const tab of tabs) {
    if (admittedTabs.has(tab.id)) continue;
    const node: SidebarTabEntry["node"] = {
      id: tab.id,
      parent_id: null,
      section: "today",
      kind: { type: "tab", tab_id: tab.id },
    };
    tree.today.push(tabEntry(node, tab, 0, entries));
  }

  previousTabEntries = entries;
  return tree;
}

/**
 * Groups one section only when every authoritative split member is present
 * and in the same folder, if in any. Other groups stay as independent rows;
 * this never clones or removes a presentation sentinel.
 */
export function sidebarDisplayUnits(
  section: SidebarSectionView,
  entries: readonly SidebarEntry[],
  splitGroup: SplitGroupView | null,
): SidebarDisplayUnit[] {
  if (splitGroup === null || splitGroup.members.length < 2) return [...entries];

  const positions = new Map<string, { index: number; entry: SidebarTabEntry }>();
  entries.forEach((entry, index) => {
    if (entry.kind === "tab") positions.set(entry.tab.id, { index, entry });
  });

  const ids = new Set<string>();
  const members: SidebarTabEntry[] = [];
  let insertionIndex = entries.length;
  for (const id of splitGroup.members) {
    const member = positions.get(id);
    if (member === undefined || ids.has(id)) return [...entries];
    if (members[0] && members[0].node.parent_id !== member.entry.node.parent_id)
      return [...entries];
    ids.add(id);
    members.push(member.entry);
    insertionIndex = Math.min(insertionIndex, member.index);
  }

  const output: SidebarDisplayUnit[] = [];
  entries.forEach((entry, index) => {
    if (index === insertionIndex) {
      output.push({
        kind: "split",
        key: `split:${section}`,
        tabs: members,
        depth: Math.min(...members.map((member) => member.depth)),
      });
    }
    if (entry.kind !== "tab" || !ids.has(entry.tab.id)) output.push(entry);
  });
  return output;
}

const holdsTab = (unit: SidebarDisplayUnit, id: string | null) =>
  (unit.kind === "tab" && unit.tab.id === id) ||
  (unit.kind === "split" && unit.tabs.some((entry) => entry.tab.id === id));

/** What a folded folder hides: all it holds but the tab in front, which is
 *  always in reach. */
export function collapsedSidebarUnits(
  units: readonly SidebarDisplayUnit[],
  activeId: string | null,
): Set<string> {
  const hidden = new Set<string>();
  let folded: number | null = null;
  for (const unit of units) {
    if (folded !== null && unit.depth <= folded) folded = null;
    if (folded !== null) {
      if (!holdsTab(unit, activeId)) hidden.add(unit.key);
    } else if (unit.kind === "folder" && unit.node.kind.collapsed) folded = unit.depth;
  }
  return hidden;
}

/** The tabs folded away in the whole sidebar, for the rail, which shows the
 *  same tabs without their folders. */
export function foldedAwayTabs(tree: SidebarTree, activeId: string | null): Set<string> {
  const ids = new Set<string>();
  for (const entries of [tree.pinned, tree.today]) {
    const hidden = collapsedSidebarUnits(entries, activeId);
    for (const entry of entries)
      if (entry.kind === "tab" && hidden.has(entry.key)) ids.add(entry.tab.id);
  }
  return ids;
}
