import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import LaunchFormation from "../components/LaunchFormation.svelte";
import { LAUNCH } from "../lib/plan";

const release = vi.hoisted(() => vi.fn());
vi.mock("$domain/surface", () => ({ holdChromeModal: () => release }));

afterEach(() => {
  vi.unstubAllGlobals();
  delete document.documentElement.dataset.theme;
});

async function launch(running: boolean) {
  const calls: string[] = [];
  // The one before it was taken away since, which let its page through.
  release.mockClear();
  const view = await render(LaunchFormation, {
    running,
    onfade: () => calls.push("fade"),
    ondone: () => calls.push("done"),
  });
  return { calls, view };
}

const canvas = (name: "sky" | "air") => document.querySelector<HTMLCanvasElement>(`canvas.${name}`);

/** What the thread has put on a canvas so far. */
function shown(name: "sky" | "air") {
  const source = canvas(name)!;
  const copy = new OffscreenCanvas(source.width, source.height);
  const context = copy.getContext("2d")!;
  context.drawImage(source, 0, 0);
  const { data } = context.getImageData(0, 0, copy.width, copy.height);
  let lit = 0;
  for (let i = 3; i < data.length; i += 4) if (data[i]! > 200) lit++;
  return { lit, share: lit / (data.length / 4), data };
}

test("prints the sky and forms the name, then fades and lets the page through", async () => {
  const { calls } = await launch(true);
  await vi.waitFor(() => expect(shown("sky").share).toBe(1), { timeout: 5000 });
  await vi.waitFor(() => expect(shown("air").lit).toBeGreaterThan(2000), { timeout: 5000 });
  expect(calls).toEqual([]);
  expect(release).not.toHaveBeenCalled();
  await vi.waitFor(() => expect(calls).toEqual(["fade", "done"]), { timeout: 5000 });
  expect(release).toHaveBeenCalledOnce();
});

/** How light the sky on screen is, from 0 to 255. */
function light() {
  const { data } = shown("sky");
  let sum = 0;
  for (let i = 0; i < data.length; i += 4) sum += data[i]! + data[i + 1]! + data[i + 2]!;
  return sum / (data.length / 4) / 3;
}

test("follows a theme that is put on before the window shows", async () => {
  await launch(false);
  await vi.waitFor(() => expect(shown("sky").share).toBe(1), { timeout: 5000 });
  expect(light()).toBeLessThan(120);
  document.documentElement.dataset.theme = "light";
  await vi.waitFor(() => expect(light()).toBeGreaterThan(140), { timeout: 5000 });
  expect(document.querySelector(".launch")!.getAttribute("data-sky")).toBe("day");
});

test("waits for the window before a dot moves or a page is let through", async () => {
  const { calls } = await launch(false);
  await vi.waitFor(() => expect(shown("sky").share).toBe(1), { timeout: 5000 });
  await new Promise((resolve) => setTimeout(resolve, 300));
  expect(shown("air").lit).toBe(0);
  expect(calls).toEqual([]);
  expect(release).not.toHaveBeenCalled();
});

test.each(["pointerdown", "keydown"])("a %s ends it at once, and only once", async (kind) => {
  const { calls } = await launch(true);
  window.dispatchEvent(new Event(kind));
  window.dispatchEvent(new Event(kind));
  expect(calls).toEqual(["fade", "done"]);
  expect(release).toHaveBeenCalledOnce();
  await new Promise((resolve) => setTimeout(resolve, LAUNCH.doneAt + 100));
  expect(calls).toEqual(["fade", "done"]);
});

test("waits for nothing when its thread cannot start", async () => {
  vi.stubGlobal(
    "Worker",
    class {
      constructor() {
        throw new Error("refused");
      }
    },
  );
  const { calls } = await launch(false);
  expect(calls).toEqual(["fade", "done"]);
  expect(release).toHaveBeenCalledOnce();
});

test("lets the page through when it is taken away early", async () => {
  const { calls, view } = await launch(true);
  await view.unmount();
  expect(release).toHaveBeenCalledOnce();
  expect(calls).toEqual([]);
});
