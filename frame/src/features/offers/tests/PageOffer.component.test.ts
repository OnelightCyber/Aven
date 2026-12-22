import { page, userEvent } from "vitest/browser";
import { beforeEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import type { PageOfferV1 } from "$shared/ipc/bindings";

const native = vi.hoisted(() => ({
  pageOffers: vi.fn(async () => [] as unknown[]),
  pageOfferAnswer: vi.fn(async (..._args: unknown[]) => ({
    status: "ok" as "ok" | "error",
    data: true,
    error: "no",
  })),
}));
vi.mock("$shared/ipc/bindings", () => ({ commands: native }));

import * as notices from "$session/notice.svelte";
import { offerFor, offerToKeep } from "../lib/page-offers.svelte";
import PageOffer from "../components/PageOffer.svelte";

const offer = (more: Partial<PageOfferV1> = {}): PageOfferV1 => ({
  id: 1,
  tab: "tab-1",
  kind: "save",
  site: "site.test",
  name: "me@site.test",
  choices: [],
  ...more,
});
const tell = (detail: unknown) =>
  window.dispatchEvent(new CustomEvent("aven:page-offers", { detail }));
/** Waits out the moment in which a fresh card takes no click. */
const settle = () => new Promise((resolve) => setTimeout(resolve, 550));

beforeEach(() => {
  native.pageOfferAnswer.mockClear();
  native.pageOfferAnswer.mockResolvedValue({ status: "ok", data: true, error: "no" });
  const shown = notices.notice();
  if (shown) notices.dismiss(shown.id);
  offerFor(null);
  tell([]);
});

test("only the offer of the tab in front is shown", () => {
  tell([offer(), offer({ id: 2, tab: "tab-2", kind: "fill" })]);
  expect(offerFor("tab-1")?.id).toBe(1);
  expect(offerFor("tab-2")?.id).toBe(2);
  expect(offerFor("tab-3")).toBeNull();
  // The column comes out for a sign-in to keep, not for a field to fill.
  expect(offerToKeep("tab-1")).toBe(1);
  expect(offerToKeep("tab-2")).toBeNull();
  tell([]);
  expect(offerFor("tab-1")).toBeNull();
});

test("what is not an offer is not shown", () => {
  for (const detail of [null, "text", [null], [{ ...offer(), kind: "open" }], [{ id: "1" }]]) {
    tell(detail);
    expect(offerFor("tab-1")).toBeNull();
  }
});

test("a sign-in is kept, never asked about again, or left", async () => {
  await render(PageOffer, { offer: offer() });
  await expect.element(page.getByText("me@site.test")).toBeInTheDocument();
  await settle();
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await vi.waitFor(() => expect(native.pageOfferAnswer).toHaveBeenCalledWith(1, "accept", null));
  await vi.waitFor(() => expect(notices.notice()?.text).toBe("Kept in your vault."));

  await page.getByRole("button", { name: "Never for this site" }).click();
  await vi.waitFor(() => expect(native.pageOfferAnswer).toHaveBeenLastCalledWith(1, "never", null));
});

test("a click aimed at what the card covered does nothing", async () => {
  await render(PageOffer, { offer: offer() });
  await page.getByRole("button", { name: "Save", exact: true }).click();
  expect(native.pageOfferAnswer).not.toHaveBeenCalled();
});

test("each sign-in kept for the site can be chosen by keyboard", async () => {
  await render(PageOffer, {
    offer: offer({
      kind: "fill",
      name: "",
      choices: [
        { id: "a", label: "me@site.test" },
        { id: "b", label: "you@site.test" },
      ],
    }),
  });
  await settle();
  (page.getByRole("button", { name: "you@site.test" }).element() as HTMLElement).focus();
  await userEvent.keyboard("{Enter}");
  await vi.waitFor(() => expect(native.pageOfferAnswer).toHaveBeenCalledWith(1, "accept", "b"));
  // Filled in plain sight: nothing more to say.
  expect(notices.notice()).toBeNull();
});

test("a page that moved on and a vault that stays shut are said so", async () => {
  native.pageOfferAnswer.mockResolvedValueOnce({ status: "ok", data: false, error: "" });
  await render(PageOffer, { offer: offer({ kind: "make", name: "" }) });
  await settle();
  const make = page.getByRole("button", { name: "Make and use a password" });
  await make.click();
  await vi.waitFor(() =>
    expect(notices.notice()?.text).toBe("The page changed. Nothing was filled."),
  );
  native.pageOfferAnswer.mockResolvedValueOnce({ status: "error", data: false, error: "shut" });
  await make.click();
  await vi.waitFor(() =>
    expect(notices.notice()?.text).toBe("That did not work: your vault could not be opened."),
  );
});
