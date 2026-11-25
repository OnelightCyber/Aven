import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const native = vi.hoisted(() => ({
  answers: [] as string[],
  asked: [] as string[],
  fails: false,
  refuses: false,
}));

vi.mock("$shared/ipc/bindings", () => ({
  commands: {
    readAloud: async (action: string) => {
      native.asked.push(action);
      if (native.fails) throw new Error("unavailable");
      if (native.refuses) return { status: "error", error: null };
      return { status: "ok", data: native.answers.shift() ?? "idle" };
    },
  },
}));

const { readAloud } = await import("..");

beforeEach(() => {
  vi.useFakeTimers();
  native.answers = [];
  native.asked = [];
  native.fails = false;
  native.refuses = false;
});
afterEach(() => {
  readAloud.dispose();
  vi.useRealTimers();
});

describe("reading aloud", () => {
  it("starts, follows the page while it reads, and lets go once it is read", async () => {
    native.answers = ["speaking", "speaking", "idle"];
    expect(await readAloud.toggle()).toBe("speaking");
    expect(readAloud.active()).toBe(true);
    await vi.advanceTimersByTimeAsync(1500);
    expect(readAloud.state()).toBe("speaking");
    await vi.advanceTimersByTimeAsync(1500);
    expect(readAloud.state()).toBe("idle");
    expect(readAloud.active()).toBe(false);
    await vi.advanceTimersByTimeAsync(6000);
    expect(native.asked).toEqual(["start", "state", "state"]);
  });

  it("stops a reading going on when toggled again", async () => {
    native.answers = ["speaking", "idle"];
    await readAloud.toggle();
    expect(await readAloud.toggle()).toBe("idle");
    expect(native.asked).toEqual(["start", "stop"]);
  });

  it("pauses and resumes", async () => {
    native.answers = ["speaking", "paused", "speaking"];
    await readAloud.toggle();
    expect(await readAloud.pause()).toBe("paused");
    expect(readAloud.active()).toBe(true);
    expect(await readAloud.resume()).toBe("speaking");
  });

  it("says why it could not start, and never keeps asking then", async () => {
    native.answers = ["no_voice"];
    expect(await readAloud.toggle()).toBe("no_voice");
    expect(readAloud.active()).toBe(false);
    native.fails = true;
    expect(await readAloud.toggle()).toBe("unavailable");
    await vi.advanceTimersByTimeAsync(6000);
    expect(native.asked).toEqual(["start", "start"]);
  });

  it("takes a refused answer as unavailable and lets a reading go", async () => {
    native.answers = ["speaking"];
    await readAloud.toggle();
    native.refuses = true;
    await vi.advanceTimersByTimeAsync(1500);
    expect(readAloud.state()).toBe("unavailable");
    expect(readAloud.active()).toBe(false);
    await vi.advanceTimersByTimeAsync(6000);
    expect(native.asked).toEqual(["start", "state"]);
  });
});
