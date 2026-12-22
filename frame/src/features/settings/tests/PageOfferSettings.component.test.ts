import { page } from "vitest/browser";
import { beforeEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";

const native = vi.hoisted(() => ({
  vaultNeverList: vi.fn(),
  vaultNeverRemove: vi.fn(),
}));
vi.mock("$shared/platform", () => ({ IS_WINDOWS: true, IS_MACOS: false }));
vi.mock("$shared/ipc/bindings", () => ({ commands: native }));

import PageOfferSettings from "../components/vault/PageOfferSettings.svelte";

beforeEach(() => {
  native.vaultNeverList.mockReset();
  native.vaultNeverList.mockResolvedValue({
    status: "ok",
    data: ["one.test", "two.test"],
  });
  native.vaultNeverRemove.mockReset();
  native.vaultNeverRemove.mockResolvedValue({ status: "ok", data: null });
});

test("a site that is never asked about can be asked about again", async () => {
  await render(PageOfferSettings, { profile: "p" });
  await expect.element(page.getByText("one.test")).toBeInTheDocument();
  await page.getByRole("button", { name: /one\.test/ }).click();
  await vi.waitFor(() => expect(native.vaultNeverRemove).toHaveBeenCalledWith("p", "one.test"));
  await expect.element(page.getByText("one.test")).not.toBeInTheDocument();
  await expect.element(page.getByText("two.test")).toBeInTheDocument();
});

test("a site that could not be taken off stays listed", async () => {
  native.vaultNeverRemove.mockResolvedValue({ status: "error", error: "shut" });
  await render(PageOfferSettings, { profile: "p" });
  await page.getByRole("button", { name: /one\.test/ }).click();
  await vi.waitFor(() => expect(native.vaultNeverRemove).toHaveBeenCalled());
  await expect.element(page.getByText("one.test")).toBeInTheDocument();
});

test("a private scope is not asked for its sites", async () => {
  const view = await render(PageOfferSettings, { profile: "p" });
  await expect.element(page.getByText("one.test")).toBeInTheDocument();
  native.vaultNeverList.mockClear();
  await view.rerender({ profile: "" });
  await expect.element(page.getByText("one.test")).not.toBeInTheDocument();
  expect(native.vaultNeverList).not.toHaveBeenCalled();
});
