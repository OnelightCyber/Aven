import { commands, type ReadAloudStateV1 } from "$shared/ipc/bindings";

/**
 * The reading aloud of the page in front, as the page last answered. The
 * page itself reads, with a voice installed on the PC; this only asks and
 * keeps the answer, asking again while a reading goes on so the control
 * goes when the page is read to its end.
 */
let reading = $state<ReadAloudStateV1>("idle");
let watch: ReturnType<typeof setInterval> | null = null;

const ACTIVE: readonly ReadAloudStateV1[] = ["speaking", "paused"];

async function ask(action: "start" | "pause" | "resume" | "stop" | "state") {
  let answer: ReadAloudStateV1;
  try {
    const result = await commands.readAloud(action);
    answer = result.status === "ok" ? result.data : "unavailable";
  } catch {
    answer = "unavailable";
  }
  reading = answer;
  if (ACTIVE.includes(answer)) {
    watch ??= setInterval(() => void ask("state"), 1500);
  } else if (watch !== null) {
    clearInterval(watch);
    watch = null;
  }
  return answer;
}

/** Where the reading is: speaking, paused, idle, or why it could not start. */
export function state(): ReadAloudStateV1 {
  return reading;
}

export function active(): boolean {
  return ACTIVE.includes(reading);
}

/** Starts reading the page in front, or stops a reading going on. */
export function toggle(): Promise<ReadAloudStateV1> {
  return ask(active() ? "stop" : "start");
}

export const pause = () => ask("pause");
export const resume = () => ask("resume");
export const stop = () => ask("stop");

export function dispose() {
  if (watch !== null) clearInterval(watch);
  watch = null;
  reading = "idle";
}
