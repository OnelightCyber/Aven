<script lang="ts">
  import {
    Cancel01Icon,
    Key01Icon,
    Location01Icon,
    Tick02Icon,
    UserIcon,
  } from "@hugeicons/core-free-icons";
  import * as m from "$shared/i18n/messages";
  import type { PageOfferAnswerV1, PageOfferV1 } from "$shared/ipc/bindings";
  import * as notices from "$session/notice.svelte";
  import SidebarCard, { type SidebarCardAction } from "$shared/ui/SidebarCard";
  import { answerOffer, type OfferOutcome } from "../lib/page-offers.svelte";

  let { offer }: { offer: PageOfferV1 } = $props();

  // A card that appears where the pointer already is must not take a click
  // aimed at what it covered.
  const SETTLE_MS = 500;
  const shownAt = performance.now();
  let busy = false;

  let keeps = $derived(offer.kind === "save" || offer.kind === "update");

  const wordFor = (outcome: OfferOutcome): string | null => {
    if (outcome === "failed") return m.page_offer_failed();
    if (outcome === "missed") return m.page_offer_missed();
    if (keeps) return m.page_offer_kept();
    return offer.kind === "make" ? m.page_offer_made() : null;
  };

  async function respond(answer: PageOfferAnswerV1, choice: string | null = null) {
    if (busy) return;
    if (answer !== "dismiss" && performance.now() - shownAt < SETTLE_MS) return;
    busy = true;
    const accepted = answer === "accept";
    const outcome = await answerOffer(offer.id, answer, choice);
    busy = false;
    const word = accepted || outcome === "failed" ? wordFor(outcome) : null;
    // The card is gone by then: what came of it is said at the column's foot.
    if (word) notices.show(word);
  }

  let title = $derived(
    {
      save: m.page_offer_save_title,
      update: m.page_offer_update_title,
      make: m.page_offer_make_title,
      fill: m.page_offer_fill_title,
      address: m.page_offer_address_title,
    }[offer.kind]({ site: offer.site }),
  );
  let detail = $derived(
    keeps
      ? offer.name || m.page_offer_no_name()
      : offer.kind === "make"
        ? m.page_offer_make_detail()
        : undefined,
  );
  let actions = $derived.by<SidebarCardAction[]>(() => {
    if (offer.kind === "fill" || offer.kind === "address")
      return offer.choices.map((choice) => ({
        label: choice.label,
        icon: offer.kind === "fill" ? UserIcon : Location01Icon,
        onclick: () => void respond("accept", choice.id),
      }));
    const never: SidebarCardAction = {
      label: m.page_offer_never(),
      icon: Cancel01Icon,
      onclick: () => void respond("never"),
    };
    if (offer.kind === "make")
      return [
        { label: m.page_offer_make(), icon: Key01Icon, onclick: () => void respond("accept") },
        never,
      ];
    return [
      {
        label: offer.kind === "save" ? m.page_offer_save() : m.page_offer_update(),
        icon: Tick02Icon,
        onclick: () => void respond("accept"),
      },
      never,
    ];
  });
</script>

<!-- Streamer mode blurs a card that names the person. -->
<div
  data-aven-page-offer={offer.kind}
  data-private={offer.name || offer.choices.length > 0 ? "" : undefined}
>
  <SidebarCard
    {title}
    {detail}
    dismissLabel={m.page_offer_dismiss()}
    ondismiss={() => void respond("dismiss")}
    {actions}
  />
</div>
