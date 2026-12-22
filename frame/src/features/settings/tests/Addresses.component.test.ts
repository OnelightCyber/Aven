import { page } from "vitest/browser";
import { beforeEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import type { AddressV1 } from "$shared/ipc/bindings";

const native = vi.hoisted(() => ({
  kept: [] as unknown[],
  addressesList: vi.fn(),
  addressSave: vi.fn(),
  addressDelete: vi.fn(),
}));
vi.mock("$shared/ipc/bindings", () => ({ commands: native }));

import Addresses from "../components/vault/Addresses.svelte";
import { countriesIn } from "../lib/countries";

const home: AddressV1 = {
  id: "a",
  label: "Home",
  given: "Ada",
  family: "Test",
  organization: "",
  line1: "1 rue du Test",
  line2: "",
  postal: "59000",
  city: "Lille",
  region: "",
  country: "FR",
  phone: "",
  email: "",
};

beforeEach(() => {
  native.kept = [];
  native.addressesList.mockReset();
  native.addressesList.mockImplementation(async () => ({ status: "ok", data: [...native.kept] }));
  native.addressSave.mockReset();
  native.addressSave.mockImplementation(async (_profile: string, address: AddressV1) => {
    native.kept = [{ ...address, id: "a" }];
    return { status: "ok", data: "a" };
  });
  native.addressDelete.mockReset();
  native.addressDelete.mockImplementation(async () => {
    native.kept = [];
    return { status: "ok", data: null };
  });
});

test("an address is added, then removed once confirmed", async () => {
  await render(Addresses, { profile: "p" });
  await expect.element(page.getByText("No address yet.")).toBeInTheDocument();
  await page.getByRole("button", { name: "Add an address" }).click();
  await page.getByLabelText("What you call it").fill("Home");
  await page.getByLabelText("City").fill("Lille");
  await page.getByRole("button", { name: "Save" }).click();
  await expect.element(page.getByText("Home")).toBeInTheDocument();
  expect(native.addressSave.mock.calls[0]?.[1]).toMatchObject({ id: "", city: "Lille" });

  await page.getByRole("button", { name: "Delete" }).click();
  expect(native.addressDelete).not.toHaveBeenCalled();
  await page
    .getByRole("button", { name: /delete/i })
    .first()
    .click();
  await vi.waitFor(() => expect(native.addressDelete).toHaveBeenCalledWith("p", "a"));
  await expect.element(page.getByText("No address yet.")).toBeInTheDocument();
});

test("an address that is refused stays in its form and says so", async () => {
  native.addressSave.mockResolvedValue({ status: "error", error: "empty" });
  await render(Addresses, { profile: "p" });
  await page.getByRole("button", { name: "Add an address" }).click();
  await page.getByRole("button", { name: "Save" }).click();
  await expect.element(page.getByRole("alert")).toBeInTheDocument();
  await expect.element(page.getByLabelText("City")).toBeInTheDocument();
});

test("another profile's addresses are never shown, and a private scope asks for none", async () => {
  native.kept = [home];
  const view = await render(Addresses, { profile: "p" });
  await expect.element(page.getByText("Home")).toBeInTheDocument();
  native.addressesList.mockClear();
  await view.rerender({ profile: "" });
  await expect.element(page.getByText("Home")).not.toBeInTheDocument();
  expect(native.addressesList).not.toHaveBeenCalled();
  await expect.element(page.getByRole("button", { name: "Add an address" })).toBeDisabled();
});

test("countries are named in the interface's language, in its order", () => {
  const french = countriesIn("fr");
  expect(french.find((entry) => entry.value === "DE")?.label).toBe("Allemagne");
  const labels = french.map((entry) => entry.label);
  expect(labels).toEqual([...labels].sort(new Intl.Collator("fr").compare));
  expect(new Set(french.map((entry) => entry.value)).size).toBe(french.length);
});
