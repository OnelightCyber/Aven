import { afterEach, expect, test, vi } from "vitest";
import { userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import FolderRow from "../components/FolderRow.svelte";
import * as naming from "../lib/folder-naming.svelte";

const native = vi.hoisted(() => {
  const ok = async () => ({ accepted: true, operation_id: null });
  return {
    rename: vi.fn(ok),
    fold: vi.fn(ok),
    step: vi.fn(ok),
    menu: vi.fn(async (..._context: unknown[]) => true),
  };
});

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    foldersRename: native.rename,
    foldersSetCollapsed: native.fold,
    foldersStep: native.step,
    folderMenuPopup: native.menu,
  });
});

afterEach(() => {
  naming.finish();
  vi.clearAllMocks();
});

async function row(props: Partial<{ collapsed: boolean; first: boolean; last: boolean }> = {}) {
  const screen = await render(FolderRow, {
    id: "f",
    name: "Trip",
    depth: 0,
    collapsed: false,
    count: 3,
    ...props,
  });
  return { screen, button: screen.getByRole("button", { name: "Trip, tabs: 3" }) };
}

test("a click folds the folder, and says how many tabs it holds", async () => {
  const { screen, button } = await row();
  await expect.element(button).toHaveAttribute("aria-expanded", "true");
  expect(screen.container.querySelector(".folder-count")).toBeNull();
  await button.click();
  expect(native.fold).toHaveBeenCalledExactlyOnceWith("f", true);
  await screen.rerender({ collapsed: true });
  await expect.element(button).toHaveAttribute("aria-expanded", "false");
  expect(screen.container.querySelector(".folder-count")?.textContent).toBe("3");
});

test("the keys fold, unfold and move it, and stop at the ends of the list", async () => {
  const { screen, button } = await row({ first: true });
  (button.element() as HTMLElement).focus();
  await userEvent.keyboard("{ArrowRight}");
  expect(native.fold).not.toHaveBeenCalled();
  await userEvent.keyboard("{ArrowLeft}");
  expect(native.fold).toHaveBeenLastCalledWith("f", true);
  await screen.rerender({ collapsed: true });
  await userEvent.keyboard("{ArrowRight}");
  expect(native.fold).toHaveBeenLastCalledWith("f", false);
  await userEvent.keyboard("{Alt>}{ArrowUp}{/Alt}");
  expect(native.step).not.toHaveBeenCalled();
  await userEvent.keyboard("{Alt>}{ArrowDown}{/Alt}");
  expect(native.step).toHaveBeenCalledExactlyOnceWith("f", true);
});

test("F2 types over the name; Enter keeps it and gives the focus back", async () => {
  const { screen, button } = await row();
  (button.element() as HTMLElement).focus();
  await userEvent.keyboard("{F2}");
  const field = screen.getByRole("textbox", { name: "Folder name" });
  await expect.element(field).toHaveFocus();
  await userEvent.keyboard("Hotels{Enter}");
  expect(native.rename).toHaveBeenCalledExactlyOnceWith("f", "Hotels");
  await expect.element(button).toHaveFocus();
});

test("Escape, an empty name and the same name rename nothing", async () => {
  const { screen, button } = await row();
  for (const typed of ["Other{Escape}", "{Backspace}{Enter}", "Trip{Enter}"]) {
    (button.element() as HTMLElement).focus();
    await userEvent.keyboard("{F2}");
    await expect.element(screen.getByRole("textbox")).toHaveFocus();
    await userEvent.keyboard(typed);
    await expect.element(button).toHaveFocus();
  }
  expect(native.rename).not.toHaveBeenCalled();
});

test("a refused change is said", async () => {
  const { notice } = await import("$session/notice.svelte");
  native.fold.mockResolvedValueOnce({ accepted: false, operation_id: null });
  const { button } = await row();
  await button.click();
  await expect.poll(() => notice()?.text).toContain("could not be changed");
});

test("its menu is native and offers only the moves there are", async () => {
  const { button } = await row({ last: true });
  button
    .element()
    .dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, clientX: 12, clientY: 34 }));
  expect(native.menu).toHaveBeenCalledExactlyOnceWith(12, 34, {
    collapsed: false,
    up: true,
    down: false,
    empty: false,
  });
});
