<script lang="ts">
  import { onDestroy, untrack } from "svelte";
  import { BookOpen01Icon } from "@hugeicons/core-free-icons";
  import { reader } from "$domain/reader";
  import { surface } from "$domain/surface";
  import { tabs } from "$domain/tabs";
  import * as m from "$shared/i18n/messages";
  import IconButton from "$shared/ui/IconButton";
  import { toggleReader } from "../lib/reader";

  // Beside the field's tray while the page in front looks like an article, or
  // shows it alone. Asked once the page is there; a new address asks again.
  let page = $derived.by(() => {
    const tab = tabs.activeTab();
    if (!tab?.url || tab.loading || tab.failure || surface.currentPage() !== null) return null;
    if ((tab.content ?? "web") !== "web" || tab.availability?.state === "sleeping") return null;
    return /^https?:/u.test(tab.url) ? `${tab.id} ${tab.url}` : null;
  });
  $effect(() => {
    const key = page;
    untrack(() => reader.follow(key));
  });
  onDestroy(() => reader.follow(null));

  let open = $derived(reader.state() === "open");
</script>

{#if open || reader.state() === "article"}
  <IconButton
    icon={BookOpen01Icon}
    label={open ? m.reader_close() : m.reader_show()}
    size={15}
    buttonSize={26}
    active={open}
    class="reader-button"
    onclick={() => void toggleReader()}
  />
{/if}

<style>
  /* The text rests in the middle of the field, so it leaves as much room on
     the side the button is not on. */
  :global(.address-field:has(.reader-button)) {
    --address-centering: 54px;
  }
</style>
