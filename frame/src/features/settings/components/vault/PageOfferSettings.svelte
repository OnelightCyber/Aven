<script lang="ts">
  import { Cancel01Icon } from "@hugeicons/core-free-icons";
  import * as m from "$shared/i18n/messages";
  import { commands } from "$shared/ipc/bindings";
  import { IS_WINDOWS } from "$shared/platform";
  import IconButton from "$shared/ui/IconButton";
  import SettingsGroup from "$shared/ui/SettingsGroup";
  import PreferenceSwitch from "../PreferenceSwitch.svelte";

  /** The profile whose vault is open, or nothing in a private scope. */
  let { profile }: { profile: string } = $props();

  let never = $state.raw<string[]>([]);
  let busy = $state(false);

  $effect(() => {
    const owner = profile;
    never = [];
    if (!owner) return;
    let live = true;
    void commands
      .vaultNeverList(owner)
      .then((result) => {
        if (live && result.status === "ok") never = result.data;
      })
      .catch(() => {});
    return () => {
      live = false;
    };
  });

  async function askAgain(site: string) {
    if (busy) return;
    busy = true;
    const owner = profile;
    try {
      const result = await commands.vaultNeverRemove(owner, site);
      if (result.status === "ok" && owner === profile)
        never = never.filter((entry) => entry !== site);
    } catch {
      // Still listed: it can be asked for again.
    } finally {
      busy = false;
    }
  }
</script>

{#if IS_WINDOWS}
  <SettingsGroup title={m.page_offers_title()}>
    <PreferenceSwitch id="passwords.offer" preference="passwords.offer" />
    <PreferenceSwitch id="addresses.offer" preference="addresses.offer" />
    {#if never.length > 0}
      <div class="never" data-private>
        <p class="lead">{m.vault_never_title()}</p>
        <ul>
          {#each never as site (site)}
            <li>
              <span class="site">{site}</span>
              <IconButton
                icon={Cancel01Icon}
                size={12}
                label={m.vault_never_remove({ site })}
                disabled={busy}
                onclick={() => void askAgain(site)}
              />
            </li>
          {/each}
        </ul>
      </div>
    {/if}
  </SettingsGroup>
{/if}

<style>
  .never {
    padding: 6px 18px 14px;
  }

  .lead {
    margin: 0;
    color: var(--color-muted);
    font-size: var(--text-label);
    line-height: 1.4;
  }

  ul {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin: 6px 0 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    gap: 2px;
    padding-inline-start: 8px;
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control);
  }

  .site {
    color: var(--color-text);
    font-size: var(--text-label);
  }
</style>
