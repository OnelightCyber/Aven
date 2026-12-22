import { afterEach, expect, test, vi } from "vitest";
import { page } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import { flushSync } from "svelte";
import "$styles/global.css";
import type { SidebarNodeView } from "$shared/ipc/bindings";
import { emitNativeEvent } from "$shared/testing/native-events";
import { revision, tabFixture } from "$shared/testing/fixtures";
import { tabs } from "$domain/tabs";
import TabList from "../components/TabList.svelte";
import { sidebarTree } from "../lib/sidebar-model";

const native = vi.hoisted(() => ({
  setEssential: vi.fn(async () => ({ accepted: true, operation_id: null })),
  split: vi.fn(async () => ({ accepted: true, operation_id: null })),
  addTab: vi.fn(async () => ({ accepted: true, operation_id: null })),
}));

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    tabsBootstrap: async () => {},
    tabsSetEssential: native.setEssential,
    tabsSplit: native.split,
    foldersAddTab: native.addTab,
    tabDragOver: async () => undefined,
    tabDrop: async () => ({ accepted: true, operation_id: null }),
  });
});

vi.mock("$domain/operations", () => ({
  settle: async () => ({ outcome: "succeeded" }),
}));

afterEach(() => {
  tabs.dispose();
  native.setEssential.mockClear();
  native.addTab.mockClear();
});

const open = ["a", "b", "c", "d"].map((id) => tabFixture({ id, title: `Tab ${id}` }));

async function list(section: "today" | "pinned" = "today", folders?: SidebarNodeView[]) {
  await page.viewport(400, 400);
  await tabs.init();
  const nodes: SidebarNodeView[] =
    folders ??
    open.map((tab) => ({
      id: tab.id,
      parent_id: null,
      section,
      kind: { type: "tab", tab_id: tab.id },
    }));
  emitNativeEvent("itemsChanged", {
    projection_revision: revision(Date.now()),
    profile: null,
    spaces: [],
    active_space_id: null,
    nodes,
    tabs: open,
    active: "a",
    split_group: null,
  });
  flushSync();
  const tree = sidebarTree(nodes, open);
  const screen = await render(TabList, {
    entries: tree[section],
    section,
    label: "Open tabs",
    splitting: false,
    onSelect: () => {},
  });
  const row = (id: string) =>
    screen.container.querySelector<HTMLElement>(`.browse-tab[data-aven-tab-id="${id}"]`)!;
  // The sidebar's scroller, whose room past the last row is still the list's.
  screen.container.setAttribute("data-tabs-drop", "");
  screen.container.style.height = "380px";
  return { row, screen };
}

function drag(handle: HTMLElement, to: { x: number; y: number }) {
  const from = handle.getBoundingClientRect();
  const start = { x: from.left + 20, y: from.top + from.height / 2 };
  const init = { bubbles: true, pointerId: 1, button: 0, isPrimary: true };
  handle.dispatchEvent(
    new PointerEvent("pointerdown", { ...init, clientX: start.x, clientY: start.y }),
  );
  handle.dispatchEvent(
    new PointerEvent("pointermove", { ...init, clientX: start.x, clientY: start.y + 8 }),
  );
  handle.dispatchEvent(new PointerEvent("pointermove", { ...init, clientX: to.x, clientY: to.y }));
  return { init, handle };
}

const frame = () => new Promise((resolve) => requestAnimationFrame(() => resolve(undefined)));

test("dragging a row down its list opens a slot and drops it there", async () => {
  const { row } = await list();
  const handle = row("a").querySelector<HTMLElement>(".tab-open")!;
  const target = row("c").getBoundingClientRect();
  const { init } = drag(handle, { x: target.left + 20, y: target.bottom - 4 });
  await frame();

  // The row waits in the slot its drop would take, a card of it is with the
  // pointer, and the rows it passed have moved up to make room.
  expect(row("a").hasAttribute("data-lifted")).toBe(true);
  expect(row("a").style.transform).toContain("translateY(");
  expect(row("b").style.transform).toContain("translateY(-");
  expect(row("c").style.transform).toContain("translateY(-");
  expect(row("d").style.transform).toBe("");
  expect(document.querySelector(".drag-card")).not.toBeNull();

  handle.dispatchEvent(
    new PointerEvent("pointerup", {
      ...init,
      clientX: target.left + 20,
      clientY: target.bottom - 4,
    }),
  );
  await expect.poll(() => native.setEssential.mock.calls.length).toBe(1);
  expect(native.setEssential).toHaveBeenCalledWith("a", false, "d");
  expect(native.split).not.toHaveBeenCalled();
});

test("letting go where it started moves nothing and puts every row back", async () => {
  const { row } = await list();
  const handle = row("b").querySelector<HTMLElement>(".tab-open")!;
  const home = row("b").getBoundingClientRect();
  const { init } = drag(handle, { x: home.left + 20, y: home.top + home.height / 2 + 4 });
  await frame();
  handle.dispatchEvent(
    new PointerEvent("pointerup", { ...init, clientX: home.left + 20, clientY: home.top + 20 }),
  );
  expect(native.setEssential).not.toHaveBeenCalled();
  await expect.poll(() => row("b").hasAttribute("data-lifted")).toBe(false);
  await expect.poll(() => row("b").style.transform).toBe("");
});

test("letting go in the room below the last row drops the tab at the end", async () => {
  const { row, screen } = await list();
  const handle = row("a").querySelector<HTMLElement>(".tab-open")!;
  const room = screen.container.getBoundingClientRect();
  const to = { x: room.left + 40, y: room.bottom - 8 };
  const { init } = drag(handle, to);
  await frame();
  expect(row("b").style.transform).toContain("translateY(-");
  expect(row("d").style.transform).toContain("translateY(-");

  handle.dispatchEvent(new PointerEvent("pointerup", { ...init, clientX: to.x, clientY: to.y }));
  await expect.poll(() => native.setEssential.mock.calls.length).toBe(1);
  expect(native.setEssential).toHaveBeenCalledWith("a", false, null);
});

test("a tab carried out of its list shows a card with its title, and the far half of the last row means after it", async () => {
  const { row } = await list("pinned");
  const handle = row("a").querySelector<HTMLElement>(".tab-open")!;
  const last = row("d").getBoundingClientRect();
  const upper = { x: last.left + 40, y: last.top + 4 };
  const { init } = drag(handle, upper);
  await frame();
  const card = document.querySelector<HTMLElement>(".drag-card");
  expect(card?.textContent).toContain("Tab a");
  const held = card!.getBoundingClientRect();
  expect(held.left).toBeGreaterThanOrEqual(0);
  expect(held.top).toBeGreaterThanOrEqual(0);

  handle.dispatchEvent(
    new PointerEvent("pointerup", { ...init, clientX: upper.x, clientY: upper.y }),
  );
  await expect.poll(() => native.setEssential.mock.calls.length).toBe(1);
  expect(native.setEssential).toHaveBeenLastCalledWith("a", false, "d");

  const lower = { x: last.left + 40, y: last.bottom - 4 };
  drag(handle, lower);
  await frame();
  handle.dispatchEvent(
    new PointerEvent("pointerup", { ...init, clientX: lower.x, clientY: lower.y }),
  );
  await expect.poll(() => native.setEssential.mock.calls.length).toBe(2);
  expect(native.setEssential).toHaveBeenLastCalledWith("a", false, null);
});

const folderNode = (id: string, collapsed = false): SidebarNodeView => ({
  id,
  parent_id: null,
  section: "today",
  kind: { type: "folder", name: id, collapsed },
});
const inFolder = (id: string, parent_id: string | null = null): SidebarNodeView => ({
  id,
  parent_id,
  section: "today",
  kind: { type: "tab", tab_id: id },
});

/** Drags a row to a point `by` below the middle of another and lets go. */
async function carry(
  { row, screen }: Awaited<ReturnType<typeof list>>,
  id: string,
  to: string,
  by: number,
) {
  const handle = row(id).querySelector<HTMLElement>(".tab-open")!;
  const target = (
    screen.container.querySelector(`[data-folder-id="${to}"]`) ?? row(to)
  ).getBoundingClientRect();
  // The press travels eight pixels before it is a drag; the row follows from there.
  const point = { x: target.left + 20, y: target.top + target.height / 2 + by + 8 };
  const { init } = drag(handle, point);
  await frame();
  const shown = {
    into: screen.container.querySelector<HTMLElement>("[data-drop-into]")?.dataset.folderId ?? null,
    nest: row(id).style.getPropertyValue("--nest-shift"),
  };
  handle.dispatchEvent(
    new PointerEvent("pointerup", { ...init, clientX: point.x, clientY: point.y }),
  );
  await frame();
  return shown;
}

test("a tab let go between a folder's tabs goes into the folder there", async () => {
  // f holds b and c; a stands before it and d after it.
  const shown = await list("today", [
    inFolder("a"),
    folderNode("f"),
    inFolder("b", "f"),
    inFolder("c", "f"),
    inFolder("d"),
  ]);
  const { nest } = await carry(shown, "a", "b", 6);
  expect(nest).toBe("13px");
  await expect.poll(() => native.addTab.mock.calls).toEqual([["a", "f", "c"]]);
  expect(native.setEssential).not.toHaveBeenCalled();
});

test("past a folder's last tab, the near half of the slot is its end and the far half is after it", async () => {
  const nodes = [
    folderNode("f"),
    inFolder("a", "f"),
    inFolder("b", "f"),
    inFolder("c"),
    inFolder("d"),
  ];
  const near = await carry(await list("today", nodes), "d", "c", -10);
  expect(near.nest).toBe("13px");
  await expect.poll(() => native.addTab.mock.calls).toEqual([["d", "f", null]]);
  expect(native.setEssential).not.toHaveBeenCalled();
});

test("a folder's last tab is let out below it without passing another row", async () => {
  const nodes = [
    folderNode("f"),
    inFolder("a", "f"),
    inFolder("b", "f"),
    inFolder("c"),
    inFolder("d"),
  ];
  const { nest } = await carry(await list("today", nodes), "b", "b", 14);
  expect(nest).toBe("-13px");
  await expect.poll(() => native.setEssential.mock.calls).toEqual([["b", false, "c"]]);
  expect(native.addTab).not.toHaveBeenCalled();
});

test("the middle of a folded folder takes the tab in, and past it is past the folder", async () => {
  const nodes = [
    inFolder("a"),
    folderNode("f", true),
    inFolder("b", "f"),
    inFolder("c"),
    inFolder("d"),
  ];
  const shown = await list("today", nodes);
  expect((await carry(shown, "d", "f", 0)).into).toBe("f");
  await expect.poll(() => native.addTab.mock.calls).toEqual([["d", "f", null]]);
  await expect.poll(() => shown.screen.container.querySelector("[data-drop-into]")).toBeNull();
});

test("a tab goes before a folder as before any other row", async () => {
  const nodes = [inFolder("a"), folderNode("f", true), inFolder("b", "f"), inFolder("c")];
  const { into } = await carry(await list("today", [...nodes, inFolder("d")]), "c", "a", 14);
  expect(into).toBeNull();
  await expect.poll(() => native.setEssential.mock.calls).toEqual([["c", false, "f"]]);
});

test("a folder's only tab let go where it was stays in it", async () => {
  const nodes = [folderNode("f"), inFolder("a", "f"), inFolder("b"), inFolder("c"), inFolder("d")];
  await carry(await list("today", nodes), "a", "a", 3);
  expect(native.addTab).not.toHaveBeenCalled();
  expect(native.setEssential).not.toHaveBeenCalled();
});

test("a pinned tab dropped on a folder of the list goes into it, on a row of it before that one", async () => {
  const pinned = open.map((tab): SidebarNodeView => ({
    ...inFolder(tab.id, tab.id === "c" || tab.id === "d" ? "f" : null),
    section: "pinned",
  }));
  const nodes = [
    ...pinned.slice(0, 2),
    { ...folderNode("f"), section: "pinned" as const },
    ...pinned.slice(2),
  ];
  const shown = await list("pinned", nodes);
  await carry(shown, "a", "f", 0);
  await expect.poll(() => native.addTab.mock.calls).toEqual([["a", "f", null]]);
  await carry(shown, "a", "c", -8);
  await expect.poll(() => native.addTab.mock.lastCall).toEqual(["a", "f", "c"]);
  await carry(shown, "a", "d", 8);
  await expect.poll(() => native.addTab.mock.lastCall).toEqual(["a", "f", null]);
  expect(native.setEssential).not.toHaveBeenCalled();
});
