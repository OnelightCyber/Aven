import {
  commands,
  type PageTranslateActionV1,
  type PageTranslationStateV1,
  type PageTranslationV1,
} from "$shared/ipc/bindings";

/**
 * Pages being shown in the person's language. Native raises the whole list
 * each time one of them changes; the interface shows the one of the tab in
 * front, and sends back what the person wants of it.
 */
let translations = $state.raw<PageTranslationV1[]>([]);
let watching = false;

const STATES: readonly PageTranslationStateV1[] = ["ask", "working", "shown", "full", "failed"];

function translationOf(value: unknown): PageTranslationV1 | null {
  if (typeof value !== "object" || value === null) return null;
  const { tab, state, provider, model, fault } = value as Record<string, unknown>;
  if (
    typeof tab !== "string" ||
    !STATES.includes(state as PageTranslationStateV1) ||
    typeof provider !== "string" ||
    typeof model !== "string"
  )
    return null;
  return {
    tab,
    state: state as PageTranslationStateV1,
    provider,
    model,
    fault: (fault ?? null) as PageTranslationV1["fault"],
  };
}

const listOf = (value: unknown): PageTranslationV1[] =>
  Array.isArray(value) ? value.flatMap((entry) => translationOf(entry) ?? []) : [];

function watch() {
  if (watching || typeof window === "undefined") return;
  watching = true;
  let told = false;
  window.addEventListener("aven:page-translations", (event) => {
    told = true;
    translations = listOf((event as CustomEvent<unknown>).detail);
  });
  try {
    // One begun before the interface was up is asked for once.
    void commands
      .pageTranslations()
      .then((standing) => {
        if (!told) translations = listOf(standing);
      })
      .catch(() => {});
  } catch {
    // Outside the app there is no native side to ask.
  }
}

/** Where the translation of `tab`'s page stands, if there is one. */
export function translationFor(tab: string | null): PageTranslationV1 | null {
  watch();
  return tab === null ? null : (translations.find((entry) => entry.tab === tab) ?? null);
}

/** Whether something waits for the person beside the page of `tab`. */
export function translationAsks(tab: string | null): boolean {
  const state = translationFor(tab)?.state;
  return state === "ask" || state === "failed";
}

/** False when the browser refused, or had nothing to do it to. */
export async function translate(
  tab: string | null,
  action: PageTranslateActionV1,
): Promise<boolean> {
  if (tab === null) return false;
  try {
    return await commands.pageTranslate(tab, action);
  } catch {
    return false;
  }
}
