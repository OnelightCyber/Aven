import { beforeEach, describe, expect, it, vi } from "vitest";

const state = vi.hoisted(() => ({
  clean: "true" as string,
  answer: null as string | null,
  fails: false,
  asked: [] as string[],
  copied: [] as string[],
}));

vi.mock("$domain/preferences", () => ({
  preferences: { value: (key: string) => (key === "privacy.clean-links" ? state.clean : "") },
}));
vi.mock("$shared/ipc/bindings", () => ({
  commands: {
    linkForCopy: async (url: string) => {
      state.asked.push(url);
      if (state.fails) throw new Error("unavailable");
      return state.answer;
    },
  },
}));

const { copyLink, linkToCopy } = await import("../links");

beforeEach(() => {
  state.clean = "true";
  state.answer = null;
  state.fails = false;
  state.asked = [];
  state.copied = [];
  vi.stubGlobal("navigator", {
    clipboard: {
      writeText: async (text: string) => {
        state.copied.push(text);
      },
    },
  });
});

describe("links as they are copied", () => {
  it("go through native's cleaning while links are kept clean", async () => {
    state.answer = "https://example.com/a?id=1";
    expect(await linkToCopy("https://example.com/a?id=1&fbclid=x")).toBe(
      "https://example.com/a?id=1",
    );
    expect(state.asked).toEqual(["https://example.com/a?id=1&fbclid=x"]);
  });

  it("go as they are when the person turned cleaning off, without asking", async () => {
    state.clean = "false";
    expect(await linkToCopy("https://example.com/a?fbclid=x")).toBe(
      "https://example.com/a?fbclid=x",
    );
    expect(state.asked).toEqual([]);
  });

  it("still go, as they are, when native refuses or cannot answer", async () => {
    expect(await linkToCopy("https://example.com/a?fbclid=x")).toBe(
      "https://example.com/a?fbclid=x",
    );
    state.fails = true;
    expect(await linkToCopy("https://example.com/b?fbclid=y")).toBe(
      "https://example.com/b?fbclid=y",
    );
  });

  it("reach the clipboard cleaned, and nothing is copied for no address", async () => {
    state.answer = "https://example.com/a";
    expect(await copyLink("https://example.com/a?gclid=x")).toBe(true);
    expect(state.copied).toEqual(["https://example.com/a"]);
    expect(await copyLink(null)).toBe(false);
    expect(await copyLink("")).toBe(false);
    expect(state.copied).toHaveLength(1);
  });

  it("say so when the clipboard refuses", async () => {
    vi.stubGlobal("navigator", {
      clipboard: {
        writeText: async () => {
          throw new Error("denied");
        },
      },
    });
    expect(await copyLink("https://example.com/")).toBe(false);
  });
});
