import { expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import * as sidebar from "$session/sidebar-mode.svelte";
import SidebarResizeHandle from "../components/SidebarResizeHandle.svelte";

const native = vi.hoisted(() => ({
  resize: vi.fn(
    async (_width: number | null, enabled: boolean, _revision: number | null) => enabled,
  ),
}));

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    sidebarResize: native.resize,
    sidebarResizeGuide: async () => true,
    sidebarSetHidden: async () => {},
    sidebarPeek: async () => {},
    sidebarSetWidth: async () => {},
    settingSet: async () => ({ operation_id: null, accepted: true }),
    settingGet: async () => null,
  });
});

test("dragged past the edge, the column goes to the shape last chosen", async () => {
  const drag = (handle: HTMLElement, from: number, to: number) => {
    const at = (type: string, clientX: number) =>
      handle.dispatchEvent(
        new PointerEvent(type, {
          bubbles: true,
          button: 0,
          clientX,
          isPrimary: true,
          pointerId: 1,
        }),
      );
    // No real pointer is down, so there is none to capture.
    handle.setPointerCapture = () => {};
    at("pointerdown", from);
    at("pointermove", to);
    at("pointerup", to);
  };
  // Native has not taken the edge over, so the handle does the dragging.
  native.resize.mockImplementation(async () => false);
  sidebar.setMode("default");
  const screen = await render(SidebarResizeHandle, { width: 240 });
  const handle = () => screen.getByRole("separator").element() as HTMLElement;
  drag(handle(), 240, 40);
  await expect.poll(sidebar.sidebarMode).toBe("hidden");
  sidebar.setMode("compact");
  sidebar.setMode("default");
  await screen.rerender({ width: 240 });
  drag(handle(), 240, 40);
  await expect.poll(sidebar.sidebarMode).toBe("compact");
  sidebar.setMode("default");
  native.resize.mockImplementation(async (_width, enabled) => enabled);
});

test("leaving for a tool switches the native guide off at the newest revision", async () => {
  const screen = await render(SidebarResizeHandle, { width: 240 });
  await expect.poll(() => native.resize.mock.calls.length).toBeGreaterThan(0);
  // A tool opening advances the revision in the same turn the handle leaves.
  sidebar.setPanelExtent(336);
  screen.unmount();
  await expect.poll(() => native.resize.mock.calls.at(-1)?.[1]).toBe(false);
  expect(native.resize.mock.calls.at(-1)?.[2]).toBe(sidebar.sidebarResizeRevision());
  sidebar.setPanelExtent(0);
});
