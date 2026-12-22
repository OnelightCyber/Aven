import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import * as notices from "$session/notice.svelte";
import ReaderButton from "../components/ReaderButton.svelte";
import ReaderLook from "../components/ReaderLook.svelte";

const native = vi.hoisted(() => ({
  reader: vi.fn(async (_action: string): Promise<string> => "article"),
  set: vi.fn(async (_key: string, _value: string) => true),
}));
const front = vi.hoisted(() => ({
  tab: { id: "1", url: "https://news.example/a", loading: false } as Record<string, unknown> | null,
  page: null as string | null,
}));

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({ readerMode: native.reader as never });
});
vi.mock("$domain/tabs", () => ({ tabs: { activeTab: () => front.tab } }));
vi.mock("$domain/surface", () => ({ surface: { currentPage: () => front.page } }));
vi.mock("$domain/preferences", () => ({
  preferences: {
    value: (key: string) =>
      ({ "reader.text-size": "19", "reader.width": "medium", "reader.theme": "auto" })[key],
    set: native.set,
  },
}));

beforeEach(() => {
  front.tab = { id: "1", url: "https://news.example/a", loading: false };
  front.page = null;
});
afterEach(() => {
  native.reader.mockReset().mockResolvedValue("article");
  native.set.mockClear();
});

const show = () => page.getByRole("button", { name: "Show the article alone" });

test("a page that looks like an article has the button, and it opens and closes the reader", async () => {
  await render(ReaderButton);
  await expect.element(show()).toBeVisible();
  native.reader.mockResolvedValue("open");
  await show().click();
  const close = page.getByRole("button", { name: "Close the reader" });
  await expect.element(close).toBeVisible();
  native.reader.mockResolvedValue("article");
  await close.click();
  await expect.element(show()).toBeVisible();
  expect(native.reader.mock.calls.map(([action]) => action)).toEqual(["state", "toggle", "toggle"]);
});

test("any other page has none", async () => {
  native.reader.mockResolvedValue("plain");
  await render(ReaderButton);
  await expect.poll(() => native.reader.mock.calls.length).toBe(1);
  await expect.element(page.getByRole("button")).not.toBeInTheDocument();
});

test("a page that is not there to read is not asked", async () => {
  for (const tab of [
    null,
    { id: "1", url: null, loading: false },
    { id: "1", url: "https://news.example/a", loading: true },
    { id: "1", url: "file:///C:/a.html", loading: false },
    { id: "1", url: "https://news.example/a", availability: { state: "sleeping" } },
    { id: "1", url: "https://news.example/a", failure: { reason: "x" } },
    { id: "1", url: "https://news.example/a", content: "source" },
  ]) {
    front.tab = tab;
    const { unmount } = await render(ReaderButton);
    await unmount();
  }
  front.tab = { id: "1", url: "https://news.example/a", loading: false };
  front.page = "settings";
  await render(ReaderButton);
  expect(native.reader).not.toHaveBeenCalled();
});

test("why the reader did not open is said", async () => {
  await render(ReaderButton);
  await expect.element(show()).toBeVisible();
  native.reader.mockResolvedValue("nothing");
  await show().click();
  await expect.poll(() => notices.notice()?.text).toBe("No article was found on this page");
  await expect.element(page.getByRole("button")).not.toBeInTheDocument();
});

test("while an article shows, how it reads can be changed beside it", async () => {
  await render(ReaderLook);
  await expect.element(page.getByRole("group", { name: "Reader" })).not.toBeInTheDocument();
  native.reader.mockResolvedValue("open");
  await render(ReaderButton);
  await expect.element(page.getByRole("group", { name: "Reader" })).toBeVisible();
  await page.getByRole("radio", { name: "Sepia" }).click();
  expect(native.set).toHaveBeenLastCalledWith("reader.theme", "sepia");
  await page.getByRole("radio", { name: "Wide" }).click();
  expect(native.set).toHaveBeenLastCalledWith("reader.width", "wide");
  const size = page.getByRole("slider", { name: "Text size" });
  (size.element() as HTMLElement).focus();
  const { userEvent } = await import("vitest/browser");
  await userEvent.keyboard("{ArrowRight}");
  await expect.poll(() => native.set.mock.lastCall).toEqual(["reader.text-size", "21"]);
});
