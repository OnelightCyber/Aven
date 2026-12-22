import { beforeEach, expect, it, vi } from "vitest";
import { run } from "../lib/folder-commands";
import * as naming from "../lib/folder-naming.svelte";

const state = vi.hoisted(() => ({
  active: "a" as string | null,
  menuTab: null as string | null,
  menuFolder: null as string | null,
  folders: {} as Record<string, string | null>,
  outcome: "applied",
  calls: [] as unknown[][],
  notices: [] as string[],
  released: 0,
}));

vi.mock("$domain/tabs", () => {
  const act =
    (name: string) =>
    async (...args: unknown[]) => {
      state.calls.push([name, ...args]);
      return { outcome: state.outcome };
    };
  return {
    tabs: {
      activeId: () => state.active,
      folderOf: (tab: string) => state.folders[tab] ?? null,
      takeMenuTarget: () => state.menuTab,
      takeMenuFolder: () => state.menuFolder,
      createFolder: act("create"),
      foldFolder: act("fold"),
      stepFolder: act("step"),
      deleteFolder: act("delete"),
    },
  };
});
vi.mock("$session/notice.svelte", () => ({
  show: (text: string) => state.notices.push(text),
}));
vi.mock("$session/sidebar-mode.svelte", () => ({
  expandBriefly: () => () => (state.released += 1),
}));

beforeEach(() => {
  naming.finish();
  Object.assign(state, {
    active: "a",
    menuTab: null,
    menuFolder: null,
    folders: {},
    outcome: "applied",
    calls: [],
    notices: [],
    released: 0,
  });
});

it("makes a folder around the active tab and names the one native gave it", async () => {
  state.folders = { a: "old" };
  run("tab.newFolder");
  await vi.waitFor(() => expect(state.calls).toEqual([["create", "a", "New folder"]]));
  await Promise.resolve();
  // Until the list shows the tab in its new folder, the old one is not it.
  expect(naming.isNaming("old")).toBe(false);
  state.folders = { a: "new" };
  expect(naming.isNaming("new")).toBe(true);
  expect(state.released).toBe(0);
  naming.finish();
  expect(state.released).toBe(1);
  expect(naming.isNaming("new")).toBe(false);
});

it("makes one around the tab a menu was opened on, and none without it", () => {
  run("tab.menu.newFolder");
  expect(state.calls).toEqual([]);
  state.menuTab = "b";
  run("tab.menu.newFolder");
  expect(state.calls).toEqual([["create", "b", "New folder"]]);
});

it("says so when native refuses, and starts no naming", async () => {
  state.outcome = "rejected";
  run("tab.newFolder");
  await vi.waitFor(() => expect(state.notices).toHaveLength(1));
  state.folders = { a: "new" };
  expect(naming.isNaming("new")).toBe(false);
});

it("applies a menu's choice to the folder it was opened on alone", () => {
  run("folder.menu.close");
  expect(state.calls).toEqual([]);
  state.menuFolder = "f";
  for (const action of ["fold", "unfold", "up", "down", "delete", "close", "anything"])
    run(`folder.menu.${action}`);
  expect(state.calls).toEqual([
    ["fold", "f", true],
    ["fold", "f", false],
    ["step", "f", false],
    ["step", "f", true],
    ["delete", "f", false],
    ["delete", "f", true],
  ]);
  run("folder.menu.rename");
  expect(naming.isNaming("f")).toBe(true);
});

it("tells how many repeated tabs were closed, and why some were not", () => {
  for (const result of ["3/0", "2/1", "0/4", "0/0"]) run(`tabs.duplicates=${result}`);
  expect(state.notices).toEqual([
    "Duplicate tabs closed: 3",
    "Duplicate tabs closed: 2. Still in use and kept: 1",
    "Duplicate tabs still in use and kept: 4",
    "No duplicate tabs in this space",
  ]);
});
