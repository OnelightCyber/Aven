<script lang="ts">
  import { Folder01Icon, ArrowRight01Icon } from "@hugeicons/core-free-icons";
  import Icon from "$shared/ui/Icon";
  import * as m from "$shared/i18n/messages";
  import { tabs } from "$domain/tabs";
  import * as notices from "$session/notice.svelte";
  import { tick } from "svelte";
  import * as naming from "../lib/folder-naming.svelte";

  let {
    id,
    name,
    depth,
    collapsed,
    count,
    first = false,
    last = false,
    motionKey,
    class: className = "",
  }: {
    id: string;
    motionKey?: string;
    name: string;
    depth: number;
    collapsed: boolean;
    /** The tabs it holds, shown or not. */
    count: number;
    /** Nothing before it, or after it, in its list to move past. */
    first?: boolean;
    last?: boolean;
    class?: string;
  } = $props();

  let button = $state<HTMLButtonElement>();
  let draft = $state("");
  const renaming = $derived(naming.isNaming(id));

  async function change(asked: ReturnType<typeof tabs.renameFolder>) {
    const { outcome } = await asked;
    if (outcome === "failed" || outcome === "rejected") notices.show(m.folder_change_failed());
  }

  const fold = (value: boolean) => {
    if (value !== collapsed) void change(tabs.foldFolder(id, value));
  };

  function finish(keep: boolean, refocus = false) {
    if (!renaming) return;
    naming.finish();
    const next = draft.trim();
    if (keep && next && next !== name) void change(tabs.renameFolder(id, next));
    if (refocus) void tick().then(() => button?.focus());
  }

  function begin(field: HTMLInputElement) {
    draft = name;
    field.value = name;
    field.focus();
    field.select();
  }

  function menu(event: MouseEvent) {
    event.preventDefault();
    tabs.openFolderMenu(id, event.clientX, event.clientY, {
      collapsed,
      up: !first,
      down: !last,
      empty: count === 0,
    });
  }

  /** F2 renames, the arrows fold it, and Alt with one moves it. */
  function key(event: KeyboardEvent) {
    const rtl = getComputedStyle(event.currentTarget as Element).direction === "rtl";
    const plain = !event.ctrlKey && !event.metaKey && !event.shiftKey;
    if (!plain || event.isComposing) return;
    if (event.altKey) {
      if (event.key !== "ArrowUp" && event.key !== "ArrowDown") return;
      const down = event.key === "ArrowDown";
      if (!(down ? last : first)) void change(tabs.stepFolder(id, down));
    } else if (event.key === "F2") naming.rename(id);
    else if (event.key === "ArrowLeft") fold(!rtl);
    else if (event.key === "ArrowRight") fold(rtl);
    else return;
    event.preventDefault();
  }
</script>

<li class={className} data-motion-key={motionKey} data-folder-id={id}>
  {#if renaming}
    <span class="folder-row" style:padding-inline-start={`${8 + Math.min(depth, 8) * 13}px`}>
      <Icon icon={Folder01Icon} size={15} />
      <input
        class="folder-name"
        aria-label={m.folder_name_field()}
        maxlength={60}
        bind:value={draft}
        use:begin
        onkeydown={(event) => {
          if (event.isComposing) return;
          if (event.key === "Enter") finish(true, true);
          if (event.key === "Escape") {
            event.stopPropagation();
            finish(false, true);
          }
        }}
        onblur={() => finish(true)}
      />
    </span>
  {:else}
    <button
      bind:this={button}
      type="button"
      class="folder-row"
      style:padding-inline-start={`${8 + Math.min(depth, 8) * 13}px`}
      aria-expanded={!collapsed}
      aria-label={m.folder_row_label({ name, count })}
      oncontextmenu={menu}
      onkeydown={key}
      onclick={() => fold(!collapsed)}
      ><Icon icon={Folder01Icon} size={15} /><span>{name}</span>{#if collapsed && count > 0}<span
          class="folder-count">{count}</span
        >{/if}<span class="folder-chevron" data-expanded={!collapsed}
        ><Icon icon={ArrowRight01Icon} size={12} /></span
      ></button
    >
  {/if}
</li>

<style>
  .folder-count {
    color: var(--color-faint);
    font-variant-numeric: tabular-nums;
  }

  .folder-name {
    box-sizing: border-box;
    flex: 1;
    min-width: 0;
    height: 24px;
    padding: 0 6px;
    border: 0;
    border-radius: var(--radius-field);
    background: var(--color-field-hover);
    box-shadow: var(--shadow-field-focus);
    color: var(--color-text);
    font: inherit;
    outline: none;
    user-select: text;
  }

  /* A tab let go here goes into the folder; the drag sets the mark. */
  li:global([data-drop-into]) > .folder-row {
    background: var(--color-fill);
    box-shadow: inset 0 0 0 1px var(--color-accent);
    color: var(--color-text);
  }
</style>
