<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import { preferences } from "$domain/preferences";
  import SettingsRow from "$shared/ui/SettingsRow";
  import Select from "$shared/ui/Select";
  import Button from "$shared/ui/Button";
  import {
    forget,
    gameName,
    gamesShown,
    MODES,
    NETWORK_LIMITS,
    profileOf,
    readProfiles,
    readSeen,
    withProfile,
    type GameMode,
  } from "../lib/game-profiles";

  // The games game mode saw, each with what game mode does while it is in
  // front. Native notes the games and checks every value it is given.
  let profiles = $derived(readProfiles(preferences.value("performance.game-profiles")));
  let seen = $derived(readSeen(preferences.value("performance.games-seen")));
  let games = $derived(gamesShown(seen, profiles));

  const modeLabels: Record<GameMode, () => string> = {
    usual: m.game_profile_mode_usual,
    ignore: m.game_profile_mode_ignore,
    pages: m.game_profile_mode_pages,
    full: m.game_profile_mode_full,
  };
  let modes = $derived(MODES.map((mode) => ({ value: mode, label: modeLabels[mode]() })));
  let networks = $derived([
    { value: "usual", label: m.game_profile_network_usual() },
    ...NETWORK_LIMITS.map((value) => ({
      value,
      label:
        value === "0"
          ? m.pref_performance_cap_off()
          : m.pref_performance_network_cap_mbps({ mbps: value }),
    })),
  ]);

  function setMode(exe: string, mode: string) {
    const current = profileOf(profiles, exe);
    void preferences.set(
      "performance.game-profiles",
      withProfile(profiles, { ...current, mode: mode as GameMode }),
    );
  }

  function setNetwork(exe: string, network: string) {
    const current = profileOf(profiles, exe);
    void preferences.set(
      "performance.game-profiles",
      withProfile(profiles, { ...current, network: network === "usual" ? null : network }),
    );
  }

  async function forgetGame(exe: string) {
    const next = forget(profiles, seen, exe);
    // One change at a time: the profile goes, then its place in the list.
    await preferences.set("performance.game-profiles", next.profiles);
    await preferences.set("performance.games-seen", next.seen);
  }
</script>

{#if games.length === 0}
  <p class="empty">{m.game_profiles_empty()}</p>
{:else}
  {#each games as exe (exe)}
    {@const profile = profileOf(profiles, exe)}
    <SettingsRow title={gameName(exe)} description={exe}>
      <div class="controls">
        <Select
          label={m.game_profile_mode({ game: gameName(exe) })}
          labelHidden
          value={profile.mode}
          disabled={preferences.saving()}
          options={modes}
          onchange={(value) => setMode(exe, value)}
        />
        <Select
          label={m.game_profile_network({ game: gameName(exe) })}
          labelHidden
          value={profile.network ?? "usual"}
          disabled={preferences.saving() || profile.mode === "ignore"}
          options={networks}
          onchange={(value) => setNetwork(exe, value)}
        />
        <Button
          variant="ghost"
          size="compact"
          disabled={preferences.saving()}
          aria-label={m.game_profile_forget_label({ game: gameName(exe) })}
          onclick={() => void forgetGame(exe)}>{m.game_profile_forget()}</Button
        >
      </div>
    </SettingsRow>
  {/each}
{/if}

<style>
  .controls {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: 8px;
  }

  .empty {
    margin: 0;
    padding: 12px 16px;
    color: var(--color-muted);
    font-size: 13px;
  }
</style>
