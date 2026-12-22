import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import SiteTuning from "../components/SiteTuning.svelte";

const stored = vi.hoisted(() => ({ values: {} as Record<string, string>, set: vi.fn() }));
vi.mock("$shared/platform", () => ({ IS_WINDOWS: true, IS_MAC: false }));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings();
});
vi.mock("$domain/preferences", async (original) => ({
  ...(await original<typeof import("$domain/preferences")>()),
  preferences: {
    value: (key: string) => stored.values[key] ?? "",
    saving: () => false,
    set: stored.set,
  },
}));

const EXCEPT = "privacy.scam-guard-except";
const guard = (values: Record<string, string>, url = "https://www.work.example/page") => {
  stored.values = values;
  return render(SiteTuning, { props: { url, tab: null } });
};

afterEach(() => vi.clearAllMocks());

test("one site is trusted by its name, and watched again", async () => {
  const name = "Stop this site from holding me";
  const watched = await guard({ [EXCEPT]: "other.example" });
  const toggle = watched.getByRole("switch", { name });
  await expect.element(toggle).toBeChecked();
  await toggle.click();
  expect(stored.set).toHaveBeenLastCalledWith(EXCEPT, "other.example\nwork.example");
  await watched.unmount();

  const trusted = await guard({ [EXCEPT]: "other.example\nwork.example" });
  await expect.element(trusted.getByRole("switch", { name })).not.toBeChecked();
  await trusted.getByRole("switch", { name }).click();
  expect(stored.set).toHaveBeenLastCalledWith(EXCEPT, "other.example");
});

test("there is nothing to trust with the guard off, or on a page of Aven's own", async () => {
  const name = "Stop this site from holding me";
  const off = await guard({ "privacy.scam-guard": "false" });
  await expect.element(off.getByRole("switch", { name })).not.toBeInTheDocument();
  await off.unmount();
  const own = await guard({}, "aven://newtab");
  await expect.element(own.getByRole("switch", { name })).not.toBeInTheDocument();
});
