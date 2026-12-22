import { page } from "vitest/browser";
import { beforeEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import type { PageTranslationV1 } from "$shared/ipc/bindings";

const native = vi.hoisted(() => ({
  pageTranslations: vi.fn(async () => [] as unknown[]),
  pageTranslate: vi.fn(async (..._args: unknown[]) => true),
  runCommand: vi.fn(async (..._args: unknown[]) => ({ operation_id: "1", accepted: true })),
}));
vi.mock("$shared/ipc/bindings", () => ({ commands: native }));

import * as notices from "$session/notice.svelte";
import { translate, translationAsks, translationFor } from "../lib/page-translation.svelte";
import PageTranslation from "../components/PageTranslation.svelte";

const standing = (more: Partial<PageTranslationV1> = {}): PageTranslationV1 => ({
  tab: "tab-1",
  state: "ask",
  provider: "Anthropic",
  model: "A model",
  fault: null,
  ...more,
});
const tell = (detail: unknown) =>
  window.dispatchEvent(new CustomEvent("aven:page-translations", { detail }));

beforeEach(() => {
  native.pageTranslate.mockClear();
  native.pageTranslate.mockResolvedValue(true);
  native.runCommand.mockClear();
  const shown = notices.notice();
  if (shown) notices.dismiss(shown.id);
  translationFor(null);
  tell([]);
});

test("each tab has its own translation, and only what waits calls for the person", () => {
  tell([standing(), standing({ tab: "tab-2", state: "shown" })]);
  expect(translationFor("tab-1")?.state).toBe("ask");
  expect(translationFor("tab-2")?.state).toBe("shown");
  expect(translationFor("tab-3")).toBeNull();
  expect(translationAsks("tab-1")).toBe(true);
  expect(translationAsks("tab-2")).toBe(false);
  for (const detail of [null, "text", [null], [{ ...standing(), state: "open" }], [{ tab: 1 }]]) {
    tell(detail);
    expect(translationFor("tab-1")).toBeNull();
  }
});

test("who the text goes to is named before anything is sent", async () => {
  await render(PageTranslation, { translation: standing() });
  await expect.element(page.getByText(/Anthropic \(A model\)/)).toBeInTheDocument();
  expect(native.pageTranslate).not.toHaveBeenCalled();
  await page.getByRole("button", { name: "Translate", exact: true }).click();
  await vi.waitFor(() => expect(native.pageTranslate).toHaveBeenCalledWith("tab-1", "agree"));
});

test("a server of the person's own is said to be theirs", async () => {
  await render(PageTranslation, { translation: standing({ provider: "your server" }) });
  await expect.element(page.getByText(/the server you set up \(A model\)/)).toBeInTheDocument();
});

test("a page that is shown translated gives its own words back", async () => {
  await render(PageTranslation, { translation: standing({ state: "shown" }) });
  await page.getByRole("button", { name: "Show the original" }).click();
  await vi.waitFor(() => expect(native.pageTranslate).toHaveBeenCalledWith("tab-1", "toggle"));
});

test("a failure says why, and leads to where it is mended", async () => {
  const refused = standing({
    state: "failed",
    fault: { reason: "model", fault: "key_refused", retry_after_ms: null },
  });
  const view = await render(PageTranslation, { translation: refused });
  await expect.element(page.getByText("This page could not be translated")).toBeInTheDocument();
  await expect.element(page.getByRole("button", { name: "Try again" })).not.toBeInTheDocument();
  await page.getByRole("button").last().click();
  await vi.waitFor(() => expect(native.runCommand).toHaveBeenCalledWith("settings.ai"));

  await view.rerender({
    translation: standing({
      state: "failed",
      fault: { reason: "model", fault: "unreachable", retry_after_ms: null },
    }),
  });
  await page.getByRole("button", { name: "Try again" }).click();
  await vi.waitFor(() => expect(native.pageTranslate).toHaveBeenCalledWith("tab-1", "toggle"));
});

test("what the browser refuses is said", async () => {
  native.pageTranslate.mockResolvedValue(false);
  await render(PageTranslation, { translation: standing() });
  await page.getByRole("button", { name: "Translate", exact: true }).click();
  await vi.waitFor(() => expect(notices.notice()?.text).toBe("There is no page to translate here"));
  native.pageTranslate.mockRejectedValue(new Error("gone"));
  expect(await translate("tab-1", "toggle")).toBe(false);
  expect(await translate(null, "toggle")).toBe(false);
});

test("the end of a very long page is said once", async () => {
  await render(PageTranslation, { translation: standing({ state: "full" }) });
  await vi.waitFor(() =>
    expect(notices.notice()?.text).toBe("This page is very long: the rest stays as it was"),
  );
  await expect.element(page.getByRole("button", { name: "Show the original" })).toBeEnabled();
});
