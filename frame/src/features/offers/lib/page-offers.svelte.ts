import {
  commands,
  type PageOfferAnswerV1,
  type PageOfferKindV1,
  type PageOfferV1,
} from "$shared/ipc/bindings";

/**
 * What native offers beside a page: to keep a sign-in, to make a password,
 * to fill what is kept. Native raises the whole list each time it changes
 * and never sends a password; the interface shows the offer of the tab in
 * front and sends the person's answer back.
 */
let offers = $state.raw<PageOfferV1[]>([]);
let watching = false;

const KINDS: readonly PageOfferKindV1[] = ["save", "update", "make", "fill", "address"];

function offerOf(value: unknown): PageOfferV1 | null {
  if (typeof value !== "object" || value === null) return null;
  const { id, tab, kind, site, name, choices } = value as Record<string, unknown>;
  if (
    typeof id !== "number" ||
    typeof tab !== "string" ||
    !KINDS.includes(kind as PageOfferKindV1) ||
    typeof site !== "string" ||
    typeof name !== "string" ||
    !Array.isArray(choices)
  )
    return null;
  return {
    id,
    tab,
    kind: kind as PageOfferKindV1,
    site,
    name,
    choices: choices.flatMap((choice: unknown) => {
      const { id, label } = (choice ?? {}) as Record<string, unknown>;
      return typeof id === "string" && typeof label === "string" ? [{ id, label }] : [];
    }),
  };
}

const listOf = (value: unknown): PageOfferV1[] =>
  Array.isArray(value) ? value.flatMap((entry) => offerOf(entry) ?? []) : [];

function watch() {
  if (watching || typeof window === "undefined") return;
  watching = true;
  let told = false;
  window.addEventListener("aven:page-offers", (event) => {
    told = true;
    offers = listOf((event as CustomEvent<unknown>).detail);
  });
  try {
    // Offers made before the interface was up are asked for once.
    void commands
      .pageOffers()
      .then((standing) => {
        if (!told) offers = listOf(standing);
      })
      .catch(() => {});
  } catch {
    // Outside the app there is no native side to ask.
  }
}

/** What is offered about the page of `tab`. */
export function offerFor(tab: string | null): PageOfferV1 | null {
  watch();
  return tab === null ? null : (offers.findLast((offer) => offer.tab === tab) ?? null);
}

/** The offer to keep a sign-in in `tab`: the one worth bringing the column
 *  out for, since the password is gone once it is missed. */
export function offerToKeep(tab: string | null): number | null {
  const offer = offerFor(tab);
  return offer && (offer.kind === "save" || offer.kind === "update") ? offer.id : null;
}

export type OfferOutcome = "done" | "missed" | "failed";

/** Sends the person's answer. `missed`: the page moved on, nothing was done. */
export async function answerOffer(
  id: number,
  answer: PageOfferAnswerV1,
  choice: string | null = null,
): Promise<OfferOutcome> {
  try {
    const result = await commands.pageOfferAnswer(id, answer, choice);
    if (result.status !== "ok") return "failed";
    return result.data ? "done" : "missed";
  } catch {
    return "failed";
  }
}
