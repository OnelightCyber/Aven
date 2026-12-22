import "$styles/global.css";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { emitNativeEvent } from "$shared/testing/native-events";
import { revision, tabFixture } from "$shared/testing/fixtures";
import { surface } from "$domain/surface";
import { tabs } from "$domain/tabs";
import { uiCommands } from "$domain/ui-commands";
import * as notices from "$session/notice.svelte";
import * as sidebar from "$session/sidebar-mode.svelte";
import Shell from "../Shell.svelte";

const native = vi.hoisted(() => ({
  take: vi.fn(async (_area: string) => ({ type: "refused", reason: "asleep" })),
  reader: vi.fn(async (_action: string): Promise<string> => "article"),
}));

vi.mock("$shared/platform", () => ({ IS_MAC: false, IS_WINDOWS: true }));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    pagePermissionCardHost: async () => {},
    tabsBootstrap: async () => {},
    sidebarSetHidden: async () => {},
    sidebarPeek: async () => {},
    sidebarSetWidth: async () => {},
    settingSet: async () => ({ accepted: true, operation_id: null }),
    screenshotTake: native.take as never,
    readerMode: native.reader as never,
  });
});

let clock = 100;
const stamp = () => revision((clock += 1));

beforeEach(async () => {
  await uiCommands.init();
  await surface.init();
  await tabs.init();
  const tab = tabFixture({ projection_revision: stamp(), url: "https://news.example/story" });
  emitNativeEvent("itemsChanged", {
    projection_revision: stamp(),
    profile: { id: "p", name: "Personal", kind: "default" },
    spaces: [],
    active_space_id: null,
    nodes: [],
    tabs: [tab],
    active: tab.id,
    split_group: null,
  });
});
afterEach(() => {
  sidebar.setMode("default");
  uiCommands.dispose();
  surface.dispose();
  tabs.dispose();
  vi.clearAllMocks();
});

test("the command for a picture loads what takes it, which says why there is none", async () => {
  await render(Shell);
  expect(native.take).not.toHaveBeenCalled();
  emitNativeEvent("uiCommand", "page.screenshot");
  await expect
    .poll(() => notices.notice()?.text)
    .toBe("This page is asleep: show it first, then take the picture");
  expect(native.take).toHaveBeenCalledExactlyOnceWith("visible");
  // A second time, with it loaded already.
  emitNativeEvent("uiCommand", "page.screenshot");
  await expect.poll(() => native.take.mock.calls.length).toBe(2);
});

test("an article puts the reader's button in the address field, and the command opens it too", async () => {
  const screen = await render(Shell);
  const show = screen.getByRole("button", { name: "Show the article alone" });
  await expect.element(show).toBeInTheDocument();
  const field = screen.container.querySelector(".address-field")!;
  expect(field.contains(show.element())).toBe(true);
  native.reader.mockResolvedValue("open");
  emitNativeEvent("uiCommand", "page.reader");
  await expect
    .element(screen.getByRole("button", { name: "Close the reader" }))
    .toBeInTheDocument();
  expect(native.reader).toHaveBeenLastCalledWith("toggle");
});

test("a narrow sidebar has no button, and still says why with a glyph", async () => {
  sidebar.setMode("compact");
  const screen = await render(Shell);
  native.reader.mockResolvedValue("nothing");
  emitNativeEvent("uiCommand", "page.reader");
  const said = screen.getByRole("status").filter({ hasText: "No article was found on this page" });
  await expect.element(said).toBeInTheDocument();
  expect(said.element().querySelector("svg")).not.toBeNull();
  await expect
    .element(screen.getByRole("button", { name: "Show the article alone" }))
    .not.toBeInTheDocument();
});
