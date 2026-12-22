<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import SettingsGroup from "$shared/ui/SettingsGroup";
  import PreferenceSwitch from "../PreferenceSwitch.svelte";
  import PreferenceSelect from "../PreferenceSelect.svelte";
  import PerformanceExceptions from "../PerformanceExceptions.svelte";
  import { IS_WINDOWS } from "$shared/platform";
  import GameProfiles from "../GameProfiles.svelte";
</script>

<SettingsGroup title={m.settings_sleeping_tabs()}
  ><PreferenceSwitch id="performance.sleep" preference="performance.sleep" /><PreferenceSelect
    id="performance.after"
    preference="performance.after"
  /></SettingsGroup
><SettingsGroup title={m.settings_resource_policy()}
  ><PreferenceSelect
    id="performance.memory"
    preference="performance.memory"
  />{#if IS_WINDOWS}<PreferenceSwitch
      id="performance.battery-saver"
      preference="performance.battery-saver"
    />{/if}</SettingsGroup
>
<SettingsGroup title={m.settings_game_mode()}
  ><PreferenceSwitch
    id="performance.game-mode"
    preference="performance.game-mode"
  />{#if IS_WINDOWS}<PreferenceSwitch
      id="performance.game-downloads"
      preference="performance.game-downloads"
    /><PreferenceSwitch
      id="performance.game-notifications"
      preference="performance.game-notifications"
    />{/if}<PreferenceSelect
    id="performance.memory-cap"
    preference="performance.memory-cap"
  /><PreferenceSelect id="performance.cpu-cap" preference="performance.cpu-cap" /><PreferenceSelect
    id="performance.network-cap"
    preference="performance.network-cap"
  /><PreferenceSelect
    id="performance.network-cap-when"
    preference="performance.network-cap-when"
  /></SettingsGroup
>
{#if IS_WINDOWS}
  <SettingsGroup title={m.pref_game_profiles()} description={m.pref_game_profiles_help()}>
    <GameProfiles />
  </SettingsGroup>
{/if}
<SettingsGroup
  title={m.pref_performance_exceptions()}
  description={m.pref_performance_exceptions_help()}
>
  <PerformanceExceptions />
</SettingsGroup>
