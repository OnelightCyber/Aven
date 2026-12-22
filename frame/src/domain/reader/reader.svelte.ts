import { commands, type ReaderActionV1, type ReaderStateV1 } from "$shared/ipc/bindings";

/**
 * Where the reader is for the page in front, as the page last answered. The
 * page itself shows its article; this only asks and keeps the answer, asking
 * again while the article shows, because the page has its own way out of it.
 */
let current = $state<ReaderStateV1>("unavailable");
/** The page the answers are about. An answer about another one says nothing. */
let page: string | null = null;
let next: ReturnType<typeof setTimeout> | null = null;

const WHILE_OPEN = 1500;
/** Many pages draw their article a moment after they load. One more look,
 *  while the page is still arriving: a window at rest wakes for nothing. */
const LATER = 1200;

function wait(delay: number | null) {
  if (next !== null) clearTimeout(next);
  next = delay === null ? null : setTimeout(() => void ask("state"), delay);
}

async function ask(action: ReaderActionV1): Promise<ReaderStateV1> {
  const asked = page;
  let answer: ReaderStateV1;
  try {
    answer = await commands.readerMode(action);
  } catch {
    answer = "unavailable";
  }
  // With no page followed (a narrow sidebar has no button) nobody would clear
  // what was kept.
  if (asked === page && page !== null) {
    // A page with no article to show has no button either.
    current = answer === "nothing" || answer === "too_large" ? "plain" : answer;
    wait(answer === "open" ? WHILE_OPEN : null);
  }
  return answer;
}

/** Open, or closed on a page that looks like an article or does not. */
export function state(): ReaderStateV1 {
  return current;
}

/**
 * Follows the page in front: `key` tells one document from the next, null
 * says there is none to read, or none yet.
 */
export function follow(key: string | null) {
  if (key === page) return;
  page = key;
  current = "unavailable";
  wait(null);
  if (key === null) return;
  void ask("state").then((answer) => {
    if (key === page && (answer === "plain" || answer === "unavailable")) wait(LATER);
  });
}

/** Shows the article of the page in front alone, or leaves it. */
export const toggle = () => ask("toggle");
