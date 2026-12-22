<script lang="ts">
  import { ArrowRight01Icon, RefreshIcon, TranslateIcon } from "@hugeicons/core-free-icons";
  import * as m from "$shared/i18n/messages";
  import { commands, type PageTranslationV1 } from "$shared/ipc/bindings";
  import * as notices from "$session/notice.svelte";
  import SidebarCard, { type SidebarCardAction } from "$shared/ui/SidebarCard";
  import { faultView } from "../lib/faults";
  import { translate } from "../lib/page-translation.svelte";

  let { translation }: { translation: PageTranslationV1 } = $props();

  /** How native names a server the person set up, which has no name. */
  const OWN_SERVER = "your server";

  let fault = $derived(translation.fault ? faultView(translation.fault) : null);

  const send = (action: "toggle" | "agree" | "dismiss") => {
    void translate(translation.tab, action).then((done) => {
      if (!done && action !== "dismiss") notices.show(m.page_translate_unavailable());
    });
  };

  // A page is only translated so far: said once, as the end is reached.
  $effect(() => {
    if (translation.state === "full") notices.show(m.page_translate_full());
  });

  let actions = $derived.by<SidebarCardAction[]>(() => {
    if (translation.state === "ask")
      return [
        { label: m.page_translate_agree(), icon: TranslateIcon, onclick: () => send("agree") },
      ];
    const fix = fault?.fix;
    if (fix)
      return [
        {
          label: fix.label,
          icon: ArrowRight01Icon,
          onclick: () => void commands.runCommand(fix.command).catch(() => {}),
        },
      ];
    // What only waiting mends can be asked for again.
    return fault && fault.retry !== "no"
      ? [{ label: m.page_translate_again(), icon: RefreshIcon, onclick: () => send("toggle") }]
      : [];
  });
</script>

<div data-aven-page-translation={translation.state}>
  {#if translation.state === "ask"}
    <SidebarCard
      title={m.page_translate_ask()}
      detail={translation.provider === OWN_SERVER
        ? m.page_translate_ask_server({ model: translation.model })
        : m.page_translate_ask_detail({
            provider: translation.provider,
            model: translation.model,
          })}
      dismissLabel={m.page_offer_dismiss()}
      ondismiss={() => send("dismiss")}
      {actions}
    />
  {:else if translation.state === "failed"}
    <SidebarCard
      title={m.page_translate_failed()}
      detail={fault?.message}
      dismissLabel={m.page_offer_dismiss()}
      ondismiss={() => send("dismiss")}
      {actions}
    />
  {:else}
    <SidebarCard
      variant="pill"
      icon={TranslateIcon}
      title={translation.state === "working" ? m.page_translate_working() : m.page_translate_back()}
      pending={translation.state === "working"}
      onclick={() => send("toggle")}
    />
  {/if}
</div>
