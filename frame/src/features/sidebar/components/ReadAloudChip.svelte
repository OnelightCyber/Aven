<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import { readAloud } from "$domain/read-aloud";
  import Icon from "$shared/ui/Icon";
  import { PauseIcon, PlayIcon, StopIcon, VolumeHighIcon } from "@hugeicons/core-free-icons";

  // The reading aloud going on, in the sidebar where pages never cover it:
  // what it is, and its pause and stop.
  let paused = $derived(readAloud.state() === "paused");
</script>

{#if readAloud.active()}
  <div class="reading" role="group" aria-label={m.read_aloud_reading()}>
    <Icon icon={VolumeHighIcon} size={14} />
    <span class="label">{m.read_aloud_reading()}</span>
    <button
      type="button"
      class="control"
      aria-label={paused ? m.read_aloud_resume() : m.read_aloud_pause()}
      title={paused ? m.read_aloud_resume() : m.read_aloud_pause()}
      onclick={() => void (paused ? readAloud.resume() : readAloud.pause())}
      ><Icon icon={paused ? PlayIcon : PauseIcon} size={14} /></button
    >
    <button
      type="button"
      class="control"
      aria-label={m.read_aloud_stop()}
      title={m.read_aloud_stop()}
      onclick={() => void readAloud.stop()}><Icon icon={StopIcon} size={14} /></button
    >
  </div>
{/if}

<style>
  .reading {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0 8px 6px;
    padding: 4px 4px 4px 10px;
    border-radius: var(--radius-row);
    background: var(--color-fill);
    color: var(--color-text);
    font-size: 12px;
  }

  .label {
    flex: 1;
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .control {
    display: grid;
    place-items: center;
    inline-size: 24px;
    block-size: 24px;
    border: 0;
    border-radius: var(--radius-control-compact);
    background: transparent;
    color: inherit;
  }

  .control:hover {
    background: var(--color-fill-hover);
  }

  .control:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: 1px;
  }
</style>
