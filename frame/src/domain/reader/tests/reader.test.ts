import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const native = vi.hoisted(() => ({
  answers: [] as string[],
  asked: [] as string[],
  held: null as Promise<string> | null,
  fails: false,
}));

vi.mock("$shared/ipc/bindings", () => ({
  commands: {
    readerMode: async (action: string) => {
      native.asked.push(action);
      if (native.fails) throw new Error("unavailable");
      return native.held ?? native.answers.shift() ?? "plain";
    },
  },
}));

const { reader } = await import("..");

beforeEach(() => {
  vi.useFakeTimers();
  native.answers = [];
  native.asked = [];
  native.held = null;
  native.fails = false;
});
afterEach(() => {
  reader.follow(null);
  vi.useRealTimers();
});

describe("reader mode", () => {
  it("says a page looks like an article once it is there", async () => {
    native.answers = ["article"];
    reader.follow("1 https://news.example/a");
    expect(reader.state()).toBe("unavailable");
    await vi.advanceTimersByTimeAsync(0);
    expect(reader.state()).toBe("article");
    await vi.advanceTimersByTimeAsync(20_000);
    expect(native.asked).toEqual(["state"]);
  });

  it("looks once more at a page that draws its article late", async () => {
    native.answers = ["plain", "article"];
    reader.follow("1 https://news.example/a");
    await vi.advanceTimersByTimeAsync(0);
    expect(reader.state()).toBe("plain");
    await vi.advanceTimersByTimeAsync(1200);
    expect(reader.state()).toBe("article");

    // One that has none is not asked for ever.
    native.asked = [];
    reader.follow("1 https://shop.example/");
    await vi.advanceTimersByTimeAsync(60_000);
    expect(native.asked).toEqual(["state", "state"]);
  });

  it("opens, and notices when the page's own way out closed it", async () => {
    native.answers = ["article", "open", "open", "article"];
    reader.follow("1 https://news.example/a");
    await vi.advanceTimersByTimeAsync(0);
    expect(await reader.toggle()).toBe("open");
    expect(reader.state()).toBe("open");
    await vi.advanceTimersByTimeAsync(1500);
    expect(reader.state()).toBe("open");
    await vi.advanceTimersByTimeAsync(1500);
    expect(reader.state()).toBe("article");
    await vi.advanceTimersByTimeAsync(20_000);
    expect(native.asked).toEqual(["state", "toggle", "state", "state"]);
  });

  it("gives no button to a page it found nothing on, and says why", async () => {
    for (const refusal of ["nothing", "too_large"]) {
      native.answers = ["article", refusal];
      reader.follow(`1 https://news.example/${refusal}`);
      await vi.advanceTimersByTimeAsync(0);
      expect(await reader.toggle()).toBe(refusal);
      expect(reader.state()).toBe("plain");
    }
  });

  it("is unavailable without a page or when native cannot be asked", async () => {
    native.fails = true;
    reader.follow("1 https://news.example/a");
    await vi.advanceTimersByTimeAsync(0);
    expect(await reader.toggle()).toBe("unavailable");
    expect(reader.state()).toBe("unavailable");
    native.asked = [];
    reader.follow(null);
    await vi.advanceTimersByTimeAsync(20_000);
    expect(native.asked).toEqual([]);
  });

  it("opens with no page followed, and leaves nothing behind for the next one", async () => {
    native.answers = ["open"];
    expect(await reader.toggle()).toBe("open");
    expect(reader.state()).toBe("unavailable");
    await vi.advanceTimersByTimeAsync(20_000);
    expect(native.asked).toEqual(["toggle"]);
  });

  it("keeps nothing of an answer about the page before", async () => {
    let answer = (_: string) => {};
    native.held = new Promise((settle) => (answer = settle));
    reader.follow("1 https://news.example/a");
    native.held = null;
    native.answers = ["plain"];
    reader.follow("1 https://shop.example/");
    await vi.advanceTimersByTimeAsync(0);
    answer("open");
    await vi.advanceTimersByTimeAsync(0);
    expect(reader.state()).toBe("plain");
  });
});
