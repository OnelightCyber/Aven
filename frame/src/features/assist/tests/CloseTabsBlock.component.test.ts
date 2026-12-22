import { expect, test, vi } from "vitest";
import { page } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import CloseTabsBlock from "../components/blocks/CloseTabsBlock.svelte";

const tabs = [
  { title: "Release notes <b>1</b>", host: "docs.example" },
  { title: "mail.example", host: "mail.example" },
];

test("every tab is named before anything can be approved", async () => {
  const ondecide = vi.fn().mockResolvedValue(true);
  render(CloseTabsBlock, { tabs, state: "confirm", inert: false, ondecide });
  await expect.element(page.getByRole("heading", { name: "Close these tabs?" })).toBeVisible();
  await expect.element(page.getByText("Release notes <b>1</b>", { exact: true })).toBeVisible();
  // A tab known by its host alone is not named twice.
  expect(page.getByText("mail.example", { exact: true }).elements()).toHaveLength(1);
  expect(ondecide).not.toHaveBeenCalled();
  await page.getByRole("button", { name: "Close tabs" }).click();
  expect(ondecide).toHaveBeenCalledExactlyOnceWith("approve");
  await expect.element(page.getByRole("button", { name: "Close tabs" })).toBeDisabled();
});

test("a choice that was not delivered can be made again", async () => {
  const ondecide = vi.fn().mockResolvedValueOnce(false).mockResolvedValue(true);
  render(CloseTabsBlock, { tabs, state: "confirm", inert: false, ondecide });
  await page.getByRole("button", { name: "Not now" }).click();
  await expect.element(page.getByRole("alert")).toBeVisible();
  await page.getByRole("button", { name: "Not now" }).click();
  expect(ondecide).toHaveBeenCalledTimes(2);
  expect(ondecide).toHaveBeenLastCalledWith("decline");
});

test("a list from an earlier or stopped reply cannot be approved", async () => {
  const ondecide = vi.fn();
  render(CloseTabsBlock, { tabs, state: "confirm", inert: true, ondecide });
  await expect.element(page.getByText("Release notes <b>1</b>", { exact: true })).toBeVisible();
  await expect.element(page.getByRole("button")).not.toBeInTheDocument();
  expect(ondecide).not.toHaveBeenCalled();
});
