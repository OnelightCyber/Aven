import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { userEvent } from "vitest/browser";
import { preferences } from "$domain/preferences";
import * as sidebar from "$session/sidebar-mode.svelte";
import SidebarOptions from "../components/appearance/SidebarOptions.svelte";

const native = vi.hoisted(() => ({
  stored: new Map<string, string>(),
  width: vi.fn(async (_width: number | null, _travel: boolean, _revision: number | null) => {}),
}));

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    searchShortcutDefaults: async () => [],
    settingGet: async (key) => native.stored.get(key) ?? null,
    settingSet: async (key, value) => {
      native.stored.set(key, value);
      return { accepted: true, operation_id: null };
    },
    sidebarSetWidth: native.width,
    sidebarSetHidden: async () => {},
  });
});

afterEach(() => {
  native.stored.clear();
  native.width.mockClear();
  sidebar.chooseWidth(240);
  preferences.dispose();
});

test("the three shapes, the player and the memory line are each kept as chosen", async () => {
  await preferences.init();
  const screen = await render(SidebarOptions);
  for (const [shape, stored] of [
    ["Compact", "compact"],
    ["Hidden", "hidden"],
    ["Expanded", "default"],
  ] as const) {
    await screen.getByRole("radio", { name: shape }).click();
    await expect.poll(() => native.stored.get("sidebar.mode")).toBe(stored);
    await expect.poll(preferences.saving).toBe(false);
  }
  for (const [name, key] of [
    ["Now playing", "sidebar.player"],
    ["Memory used", "sidebar.memory"],
  ] as const) {
    const choice = screen.getByRole("switch", { name });
    await expect.element(choice).toBeChecked();
    await choice.click();
    await expect.poll(() => native.stored.get(key)).toBe("false");
    await expect.poll(preferences.saving).toBe(false);
  }
});

test("the column takes a new width once, when the slider is let go, and never past its bounds", async () => {
  await preferences.init();
  const screen = await render(SidebarOptions);
  const slider = screen.getByRole("slider", { name: "Width" });
  await expect.element(slider).toHaveAttribute("aria-valuenow", "240");
  slider.element().focus();
  await userEvent.keyboard("{ArrowRight}");
  await expect.poll(sidebar.expanded).toBe(250);
  await expect.poll(() => native.stored.get("sidebar.width")).toBe("250");
  expect(native.width.mock.calls.map(([width]) => width)).toEqual([250]);
  await userEvent.keyboard("{Home}");
  await userEvent.keyboard("{ArrowLeft}");
  await expect.poll(sidebar.expanded).toBe(sidebar.MIN_EXPANDED_WIDTH);
});
