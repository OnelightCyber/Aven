import { describe, expect, it } from "vitest";
import type { SidebarNodeView, SplitGroupView, TabView } from "$shared/ipc/bindings";
import {
  collapsedSidebarUnits,
  foldedAwayTabs,
  sidebarDisplayUnits,
  sidebarTree,
} from "../lib/sidebar-model";

function tab(id: string): TabView {
  return {
    id,
    projection_revision: id.padStart(32, "0"),
    title: `Tab ${id}`,
    url: `https://${id}.example/`,
    loading: false,
    can_go_back: false,
    can_go_forward: false,
    icon: null,
  };
}

function tabNode(
  id: string,
  section: SidebarNodeView["section"] = "today",
  parent_id: string | null = null,
): SidebarNodeView {
  return { id, parent_id, section, kind: { type: "tab", tab_id: id } };
}

describe("authoritative sidebar model", () => {
  it("preserves native section, pre-order, and folder depth", () => {
    const nodes: SidebarNodeView[] = [
      {
        id: "f",
        parent_id: null,
        section: "pinned",
        kind: { type: "folder", name: "Work", collapsed: false },
      },
      tabNode("a", "pinned", "f"),
      tabNode("b"),
    ];
    const tree = sidebarTree(nodes, [tab("a"), tab("b")]);

    expect(tree.pinned.map((entry) => [entry.kind, entry.depth])).toEqual([
      ["folder", 0],
      ["tab", 1],
    ]);
    expect(tree.today.map((entry) => entry.key)).toEqual(["tab:b"]);
  });

  it("rejects malformed links while retaining one fallback row per authoritative tab", () => {
    const nodes: SidebarNodeView[] = [
      tabNode("a", "pinned", "missing"),
      tabNode("a"),
      tabNode("a"),
    ];
    const tree = sidebarTree(nodes, [tab("a"), tab("b")]);
    const ids = Object.values(tree)
      .flat()
      .filter((entry) => entry.kind === "tab")
      .map((entry) => (entry.kind === "tab" ? entry.tab.id : ""));

    expect(ids.sort()).toEqual(["a", "b"]);
  });

  it("groups a valid same-section split once in native member order", () => {
    const tree = sidebarTree(
      [tabNode("a"), tabNode("b"), tabNode("c")],
      [tab("a"), tab("b"), tab("c")],
    );
    const split: SplitGroupView = { members: ["b", "a"] };
    const units = sidebarDisplayUnits("today", tree.today, split);

    expect(units.map((unit) => unit.kind)).toEqual(["split", "tab"]);
    const group = units[0];
    expect(group?.kind === "split" ? group.tabs.map((entry) => entry.tab.id) : []).toEqual([
      "b",
      "a",
    ]);
  });

  it("fails a cross-section or unknown split back to independent rows", () => {
    const tree = sidebarTree([tabNode("a", "pinned"), tabNode("b")], [tab("a"), tab("b")]);
    expect(
      sidebarDisplayUnits("today", tree.today, { members: ["a", "b"] }).map((unit) => unit.kind),
    ).toEqual(["tab"]);
  });
});

describe("folders in the sidebar", () => {
  const folderNode = (id: string, collapsed: boolean): SidebarNodeView => ({
    id,
    parent_id: null,
    section: "today",
    kind: { type: "folder", name: id, collapsed },
  });
  const all = ["a", "b", "c", "d"].map(tab);
  const tree = (collapsed: boolean) =>
    sidebarTree(
      [
        folderNode("f", collapsed),
        tabNode("a", "today", "f"),
        tabNode("b", "today", "f"),
        folderNode("g", false),
        tabNode("c", "today", "g"),
        tabNode("d"),
      ],
      all,
    );

  it("hides what a folded folder holds and nothing after it", () => {
    expect([...collapsedSidebarUnits(tree(true).today, "d")]).toEqual(["tab:a", "tab:b"]);
    expect([...collapsedSidebarUnits(tree(false).today, "d")]).toEqual([]);
  });

  it("keeps the tab in front in reach, alone or in its split", () => {
    expect([...collapsedSidebarUnits(tree(true).today, "b")]).toEqual(["tab:a"]);
    const units = sidebarDisplayUnits("today", tree(true).today, { members: ["a", "b"] });
    expect(units.map((unit) => unit.kind)).toEqual(["folder", "split", "folder", "tab", "tab"]);
    expect([...collapsedSidebarUnits(units, "b")]).toEqual([]);
    expect([...collapsedSidebarUnits(units, "d")]).toEqual(["split:today"]);
  });

  it("gives the rail the same tabs without their folders", () => {
    expect([...foldedAwayTabs(tree(true), "a")]).toEqual(["b"]);
    expect([...foldedAwayTabs(tree(false), "d")]).toEqual([]);
  });

  it("does not draw a split across the edge of a folder as one row", () => {
    const units = sidebarDisplayUnits("today", tree(false).today, { members: ["b", "d"] });
    expect(units.every((unit) => unit.kind !== "split")).toBe(true);
  });
});
