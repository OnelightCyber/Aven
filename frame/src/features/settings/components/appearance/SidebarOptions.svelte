<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import { preferences } from "$domain/preferences";
  import {
    MAX_EXPANDED_WIDTH,
    MIN_EXPANDED_WIDTH,
    chooseWidth,
    expanded,
  } from "$session/sidebar-mode.svelte";
  import SegmentedControl from "$shared/ui/SegmentedControl";
  import SettingsGroup from "$shared/ui/SettingsGroup";
  import SettingsRow from "$shared/ui/SettingsRow";
  import Slider from "$shared/ui/Slider";
  import PreferenceSwitch from "../PreferenceSwitch.svelte";

  // The column takes its new width when the slider is let go: this page sits
  // beside it, and would move under the pointer while it is dragged.
  let dragged = $state<number | null>(null);
</script>

<SettingsGroup title={m.settings_sidebar()}>
  <SettingsRow
    settingId="appearance.sidebar"
    title={m.settings_sidebar_shape()}
    description={m.settings_sidebar_desc()}
  >
    <SegmentedControl
      label={m.settings_sidebar_shape()}
      size="compact"
      value={preferences.value("sidebar.mode")}
      disabled={preferences.saving()}
      options={[
        { value: "default", label: m.settings_expanded() },
        { value: "compact", label: m.settings_compact() },
        { value: "hidden", label: m.settings_hidden() },
      ]}
      onchange={(shape) => void preferences.set("sidebar.mode", shape)}
    />
  </SettingsRow>
  <SettingsRow
    settingId="appearance.sidebar-width"
    title={m.settings_sidebar_width()}
    description={m.settings_sidebar_width_desc()}
  >
    <div class="width">
      <Slider
        label={m.settings_sidebar_width()}
        slim
        min={MIN_EXPANDED_WIDTH}
        max={MAX_EXPANDED_WIDTH}
        step={10}
        value={dragged ?? expanded()}
        format={(value) => `${value} px`}
        onchange={(value) => (dragged = value)}
        oncommit={(value) => {
          dragged = null;
          chooseWidth(value);
        }}
      />
    </div>
  </SettingsRow>
  <PreferenceSwitch id="sidebar.player" preference="sidebar.player" />
  <PreferenceSwitch id="sidebar.memory" preference="sidebar.memory" />
</SettingsGroup>

<style>
  .width {
    inline-size: 220px;
  }
</style>
