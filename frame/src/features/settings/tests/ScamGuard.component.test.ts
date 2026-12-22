import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import PrivacyPage from "../components/sections/PrivacyPage.svelte";

const stored = vi.hoisted(() => ({ values: {} as Record<string, string>, set: vi.fn() }));
vi.mock("$shared/platform", () => ({ IS_WINDOWS: true, IS_MAC: false }));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({ windowsReputationManaged: async () => false });
});
vi.mock("$domain/preferences", async (original) => ({
  ...(await original<typeof import("$domain/preferences")>()),
  preferences: {
    value: (key: string) => stored.values[key] ?? "true",
    saving: () => false,
    saveFailed: () => false,
    set: stored.set,
  },
}));
vi.mock("$domain/tabs", () => ({ tabs: { profile: () => ({ id: "profile" }) } }));
vi.mock("$domain/permissions", () => ({
  sitePermissions: { list: async () => null, set: vi.fn() },
}));
vi.mock("$domain/blocker", () => ({
  blocker: {
    status: () => ({
      protection: "disabled",
      preference: "authoritative",
      desired_enabled: false,
      can_enable: true,
      can_refresh_sources: true,
      source_phase: "fresh",
      retryable: false,
    }),
    refresh: vi.fn().mockResolvedValue(undefined),
  },
}));
vi.mock("$domain/credentials", () => ({
  browserCredentials: {
    current: () => null,
    activate: vi.fn().mockResolvedValue(undefined),
    deactivate: vi.fn(),
  },
  browserPasskeyStatus: () => "",
}));

afterEach(() => vi.clearAllMocks());

const LISTS = {
  "privacy.cookie-banners-except": "",
  "privacy.scam-guard-except": "work.example",
};

test("the scam guard has its switch, and the sites it leaves alone can be taken off", async () => {
  stored.values = LISTS;
  const screen = await render(PrivacyPage);
  const toggle = screen.getByRole("switch", { name: "Stop pages that try to hold you" });
  await expect.element(toggle).toBeChecked();
  expect(screen.container.textContent).toContain("nothing is sent");
  await screen.getByRole("button", { name: /work\.example/ }).click();
  expect(stored.set).toHaveBeenLastCalledWith("privacy.scam-guard-except", "");
  await toggle.click();
  expect(stored.set).toHaveBeenLastCalledWith("privacy.scam-guard", "false");
});

test("turned off, the scam guard has no sites to show", async () => {
  stored.values = { ...LISTS, "privacy.scam-guard": "false" };
  const screen = await render(PrivacyPage);
  await expect
    .element(screen.getByRole("switch", { name: "Stop pages that try to hold you" }))
    .not.toBeChecked();
  expect(screen.container.textContent).not.toContain("work.example");
});
