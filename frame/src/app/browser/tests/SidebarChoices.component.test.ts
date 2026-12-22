import "$styles/global.css";
import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { emitNativeEvent } from "$shared/testing/native-events";
import { favicons } from "$domain/favicons";
import { mediaPlayer } from "$domain/media-player";
import { preferences } from "$domain/preferences";
import { surface } from "$domain/surface";
import { tabs } from "$domain/tabs";
import { loadSettings } from "$features/settings";
import * as sidebar from "$session/sidebar-mode.svelte";
import Shell from "../Shell.svelte";

const native = vi.hoisted(() => ({ stored: new Map<string, string>() }));

vi.mock("../WorkWorkspace.svelte", async () => await import("./StageStub.svelte"));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    pagePermissionCardHost: async () => {},
    tabsBootstrap: async () => {},
    sidebarSetHidden: async () => {},
    sidebarPeek: async () => {},
    sidebarSetWidth: async () => {},
    sidebarResize: async () => false,
    sidebarResizeGuide: async () => true,
    settingGet: async (key) => native.stored.get(key) ?? null,
    settingSet: async () => ({ accepted: true, operation_id: null }),
    searchShortcutDefaults: async () => [],
    keymapEntries: async () => [],
    mediaPlayer: async () => ({ accepted: true, operation_id: "player" }),
  });
});

await loadSettings();

afterEach(() => {
  native.stored.clear();
  sidebar.setMode("default");
  mediaPlayer.dispose();
  favicons.dispose();
  surface.dispose();
  tabs.dispose();
  preferences.dispose();
});

async function playing() {
  await preferences.init();
  await mediaPlayer.init();
  const screen = await render(Shell);
  window.dispatchEvent(
    new CustomEvent("aven:resources", {
      detail: { memory: 440, game: false, throttled: false, battery: false },
    }),
  );
  emitNativeEvent("mediaPlayerChanged", {
    tab_id: "tab-1",
    title: "Night Drive",
    artist: "Neon Coast",
    icon: null,
    duration: 200,
    position: 50,
    rate: 1,
    playing: false,
    waiting: false,
    can_pip: true,
    in_pip: false,
    muted: false,
    can_mute: true,
  });
  return screen;
}

test("the player and the memory line show unless the person turned them off", async () => {
  const screen = await playing();
  await expect.element(screen.getByText("Night Drive").first()).toBeVisible();
  await expect.poll(() => screen.container.querySelector(".meter")).not.toBeNull();
  await screen.unmount();
  preferences.dispose();
  mediaPlayer.dispose();

  native.stored.set("sidebar.player", "false").set("sidebar.memory", "false");
  const quiet = await playing();
  // Longer than either takes to appear when it may.
  await new Promise((done) => setTimeout(done, 400));
  expect(quiet.container.textContent).not.toContain("Night Drive");
  expect(quiet.container.querySelector(".meter")).toBeNull();
});

test("the settings get the whole column from a kept rail, and give it back", async () => {
  await preferences.init();
  await surface.init();
  await tabs.init();
  sidebar.setMode("compact");
  await render(Shell);
  expect(sidebar.effectiveWidth()).toBe(sidebar.COMPACT_WIDTH);
  emitNativeEvent("uiCommand", "browser.settings");
  await expect.poll(sidebar.effectiveWidth).toBe(sidebar.expanded());
  expect(sidebar.sidebarMode()).toBe("compact");
  emitNativeEvent("uiCommand", "browser.return");
  await expect.poll(sidebar.effectiveWidth).toBe(sidebar.COMPACT_WIDTH);
});
