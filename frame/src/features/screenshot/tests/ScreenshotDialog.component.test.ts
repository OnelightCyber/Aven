import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import * as screenshotRequest from "$session/screenshot-request.svelte";
import * as notices from "$session/notice.svelte";
import ScreenshotDialog from "../components/ScreenshotDialog.svelte";

const native = vi.hoisted(() => ({
  modal: vi.fn(async (_open: boolean) => {}),
  take: vi.fn(),
  finish: vi.fn(),
  drop: vi.fn(async (_id: string) => {}),
}));

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    chromeModal: native.modal,
    screenshotTake: native.take as never,
    screenshotFinish: native.finish as never,
    screenshotDrop: native.drop as never,
  });
});

/** A picture of the size said, drawn here. */
function picture(width: number, height: number) {
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  canvas.getContext("2d")!.fillRect(0, 0, width, height);
  return canvas.toDataURL();
}

const taken = (id: string, width: number, height: number, cut = false) => ({
  type: "taken",
  id,
  address: picture(width, height),
  width,
  height,
  cut,
  left: 40,
  top: 20,
  shown_width: 300,
  shown_height: 200,
});

afterEach(() => {
  screenshotRequest.done();
  native.modal.mockClear();
  native.drop.mockClear();
  native.take.mockReset();
  native.finish.mockReset();
});

const stage = () => page.getByRole("application", { name: "Picture of the page" });

async function choosing(answer = taken("1", 600, 400)) {
  native.take.mockResolvedValueOnce(answer);
  await render(ScreenshotDialog);
  screenshotRequest.ask();
  await expect.element(stage()).toBeVisible();
}

test("the picture is taken before the page is held off, and stands in its place", async () => {
  await choosing();
  expect(native.take).toHaveBeenCalledExactlyOnceWith("visible");
  await expect.poll(() => native.modal.mock.lastCall).toEqual([true]);
  expect(native.take.mock.invocationCallOrder[0]).toBeLessThan(
    native.modal.mock.invocationCallOrder.at(-1)!,
  );
  expect(stage().element().getBoundingClientRect()).toMatchObject({
    left: 40,
    top: 20,
    width: 300,
    height: 200,
  });
  expect(document.activeElement).toBe(stage().element());
});

test("Enter takes all of it", async () => {
  await choosing();
  native.finish.mockResolvedValue({ type: "copied" });
  await userEvent.keyboard("{Enter}");
  await expect.element(page.getByRole("dialog")).not.toBeInTheDocument();
  expect(native.finish).toHaveBeenCalledExactlyOnceWith("1", null, "copy");
  expect(notices.notice()?.text).toBe("Picture copied");
  expect(screenshotRequest.pending()).toBe(false);
  await expect.poll(() => native.modal.mock.lastCall).toEqual([false]);
});

test("Escape takes nothing and lets the picture go", async () => {
  await choosing();
  await userEvent.keyboard("{Escape}");
  await expect.element(page.getByRole("dialog")).not.toBeInTheDocument();
  expect(native.finish).not.toHaveBeenCalled();
  expect(native.drop).toHaveBeenCalledWith("1");
  await expect.poll(() => native.modal.mock.lastCall).toEqual([false]);
});

test("a rectangle drawn over it is sent in the picture's own pixels", async () => {
  await choosing();
  const sheet = stage().element().firstElementChild as HTMLElement;
  const pointer = (type: string, x: number, y: number) =>
    sheet.dispatchEvent(
      new PointerEvent(type, {
        bubbles: true,
        cancelable: true,
        button: 0,
        pointerId: 1,
        clientX: 40 + x,
        clientY: 20 + y,
      }),
    );
  // No real pointer is down to be captured.
  sheet.setPointerCapture = () => {};
  pointer("pointerdown", 50, 40);
  pointer("pointermove", 150, 100);
  pointer("pointerup", 150, 100);
  await expect.element(page.getByText("200 by 120 pixels")).toBeVisible();
  native.finish.mockResolvedValue({ type: "saved" });
  await page.getByRole("button", { name: "Save" }).click();
  expect(native.finish).toHaveBeenCalledExactlyOnceWith(
    "1",
    { x: 100, y: 80, width: 200, height: 120 },
    "save",
  );
  await expect.poll(() => notices.notice()?.text).toBe("Picture saved in your download folder");
});

test("the keyboard draws, moves and sizes it", async () => {
  await choosing();
  await userEvent.keyboard("{ArrowRight}");
  await expect.element(page.getByText("300 by 200 pixels")).toBeVisible();
  await userEvent.keyboard("{ArrowRight}{Shift>}{ArrowDown}{/Shift}");
  await expect.element(page.getByText("300 by 220 pixels")).toBeVisible();
  native.finish.mockResolvedValue({ type: "copied" });
  await userEvent.keyboard("{Enter}");
  expect(native.finish).toHaveBeenCalledExactlyOnceWith(
    "1",
    { x: 170, y: 100, width: 300, height: 220 },
    "copy",
  );
});

test("the whole page is taken with the page on screen, and a cut one says so", async () => {
  await choosing();
  let shownAgain = false;
  native.take.mockImplementationOnce(async () => {
    await expect.poll(() => native.modal.mock.lastCall).toEqual([false]);
    shownAgain = true;
    return taken("2", 600, 2400, true);
  });
  await page.getByRole("button", { name: "Whole page" }).click();
  await expect.element(page.getByText("600 by 2400 pixels")).toBeVisible();
  expect(shownAgain).toBe(true);
  expect(native.take).toHaveBeenLastCalledWith("whole");
  await expect
    .element(page.getByText("This page is too long for one picture: its end is missing"))
    .toBeVisible();
  await expect.poll(() => native.modal.mock.lastCall).toEqual([true]);
});

test("a whole page that could not be taken leaves the picture there was", async () => {
  await choosing();
  native.take.mockResolvedValueOnce({ type: "refused", reason: "too_large" });
  await page.getByRole("button", { name: "Whole page" }).click();
  await expect
    .element(page.getByRole("alert"))
    .toHaveTextContent("This page is too large for a picture");
  native.finish.mockResolvedValue({ type: "copied" });
  await page.getByRole("button", { name: "Copy" }).click();
  expect(native.finish).toHaveBeenCalledExactlyOnceWith("1", null, "copy");
});

test("a copy or a save that fails is said and can be tried again", async () => {
  await choosing();
  native.finish.mockResolvedValueOnce({ type: "refused", reason: "clipboard" });
  await page.getByRole("button", { name: "Copy" }).click();
  await expect.element(page.getByRole("alert")).toHaveTextContent("could not be copied");
  native.finish.mockResolvedValueOnce({ type: "refused", reason: "disk" });
  await page.getByRole("button", { name: "Save" }).click();
  await expect.element(page.getByRole("alert")).toHaveTextContent("could not be saved");
  native.finish.mockRejectedValueOnce(new Error("unavailable"));
  await page.getByRole("button", { name: "Save" }).click();
  await expect.element(page.getByRole("alert")).toHaveTextContent("could not be taken");
  native.finish.mockResolvedValueOnce({ type: "saved" });
  await page.getByRole("button", { name: "Save" }).click();
  await expect.element(page.getByRole("dialog")).not.toBeInTheDocument();
});

test("a page that cannot be pictured says why, and is never held off", async () => {
  await render(ScreenshotDialog);
  for (const [reason, text] of [
    ["no_page", "Open a web page to take a picture of it"],
    ["asleep", "This page is asleep: show it first, then take the picture"],
    ["moved", "The page changed while its picture was taken. Try again."],
    ["full_screen", "Leave full screen to take a picture of this page"],
    ["hidden", "The picture could not be taken. Try again."],
  ]) {
    native.take.mockResolvedValueOnce({ type: "refused", reason });
    screenshotRequest.ask();
    await expect.poll(() => notices.notice()?.text).toBe(text);
    await expect.poll(() => screenshotRequest.pending()).toBe(false);
  }
  await expect.element(page.getByRole("dialog")).not.toBeInTheDocument();
  expect(native.modal).not.toHaveBeenCalledWith(true);
});
