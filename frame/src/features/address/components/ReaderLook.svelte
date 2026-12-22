<script lang="ts">
  import { preferences } from "$domain/preferences";
  import { reader, readerLook } from "$domain/reader";
  import * as m from "$shared/i18n/messages";
  import SegmentedControl from "$shared/ui/SegmentedControl";
  import Slider from "$shared/ui/Slider";

  // How the article reads, while one shows: the choices Settings has, where
  // the person sees what they change.
  const named = (options: { value: string; label: () => string }[]) =>
    options.map(({ value, label }) => ({ value, label: label() }));
  const sizes = readerLook.TEXT_SIZES.map(({ value }) => value);
  let at = $derived(Math.max(0, sizes.indexOf(preferences.value("reader.text-size"))));
</script>

{#if reader.state() === "open"}
  <div class="look" role="group" aria-label={m.settings_reader()} data-tray-tools>
    <div class="row">
      <span class="name">{m.pref_reader_text_size()}</span>
      <span class="rail">
        <Slider
          label={m.pref_reader_text_size()}
          value={at}
          min={0}
          max={sizes.length - 1}
          step={1}
          slim
          format={(index) => sizes[Math.round(index)] ?? ""}
          onchange={(index) => {
            const size = sizes[Math.round(index)];
            if (size) void preferences.set("reader.text-size", size);
          }}
        />
      </span>
    </div>
    <SegmentedControl
      label={m.pref_reader_width()}
      options={named(readerLook.WIDTHS)}
      value={preferences.value("reader.width")}
      size="compact"
      full
      onchange={(value) => void preferences.set("reader.width", value)}
    />
    <SegmentedControl
      label={m.pref_reader_theme()}
      options={named(readerLook.THEMES)}
      value={preferences.value("reader.theme")}
      size="compact"
      full
      onchange={(value) => void preferences.set("reader.theme", value)}
    />
  </div>
{/if}

<style>
  .look {
    display: grid;
    gap: 6px;
    padding-inline: var(--menu-item-inset) calc(var(--menu-item-inset) - 4px);
  }

  .row {
    display: flex;
    align-items: center;
    gap: 8px;
    min-block-size: var(--menu-row);
  }

  .name {
    flex: 1;
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .rail {
    flex: 0 0 46%;
    min-inline-size: 0;
  }
</style>
