<script lang="ts">
  import { Delete02Icon, PencilEdit02Icon } from "@hugeicons/core-free-icons";
  import * as m from "$shared/i18n/messages";
  import { getLocale } from "$shared/i18n/runtime";
  import { commands, type AddressV1 } from "$shared/ipc/bindings";
  import Button from "$shared/ui/Button";
  import Field from "$shared/ui/Field";
  import IconButton from "$shared/ui/IconButton";
  import Select from "$shared/ui/Select";
  import SettingsGroup from "$shared/ui/SettingsGroup";
  import { countriesIn } from "../../lib/countries";

  /** The profile whose addresses these are, or nothing in a private scope. */
  let { profile }: { profile: string } = $props();

  const EMPTY: AddressV1 = {
    id: "",
    label: "",
    given: "",
    family: "",
    organization: "",
    line1: "",
    line2: "",
    postal: "",
    city: "",
    region: "",
    country: "",
    phone: "",
    email: "",
  };

  let addresses = $state.raw<AddressV1[]>([]);
  let editing = $state<AddressV1 | null>(null);
  let confirming = $state<string | null>(null);
  let busy = $state(false);
  let failed = $state(false);

  const countries = $derived([
    { value: "", label: m.address_country_none() },
    ...countriesIn(getLocale()),
  ]);
  const titleOf = (address: AddressV1) =>
    address.label ||
    [address.line1, address.city].filter(Boolean).join(", ") ||
    [address.given, address.family].filter(Boolean).join(" ") ||
    address.email;
  const summaryOf = (address: AddressV1) =>
    [
      [address.given, address.family].filter(Boolean).join(" "),
      address.line1,
      [address.postal, address.city].filter(Boolean).join(" "),
    ]
      .filter(Boolean)
      .join(" · ");

  async function reload(owner: string) {
    try {
      const result = await commands.addressesList(owner);
      if (owner !== profile) return;
      failed = result.status !== "ok";
      if (result.status === "ok") addresses = result.data;
    } catch {
      failed = owner === profile;
    }
  }

  $effect(() => {
    // Another profile's addresses are never left shown under this one's.
    addresses = [];
    editing = null;
    confirming = null;
    if (profile) void reload(profile);
  });

  /** Runs one change, then reads the list again. */
  async function change(
    run: (owner: string) => Promise<{ status: "ok" | "error" }>,
  ): Promise<boolean> {
    if (busy || !profile) return false;
    busy = true;
    const owner = profile;
    try {
      const result = await run(owner);
      failed = result.status !== "ok";
      if (!failed) await reload(owner);
      return !failed;
    } catch {
      failed = true;
      return false;
    } finally {
      busy = false;
    }
  }

  async function save() {
    const address = editing;
    if (address === null) return;
    if (await change((owner) => commands.addressSave(owner, $state.snapshot(address))))
      editing = null;
  }

  async function remove(id: string) {
    if (await change((owner) => commands.addressDelete(owner, id))) confirming = null;
  }
</script>

<SettingsGroup title={m.addresses_title()} description={m.addresses_note()}>
  {#if editing}
    <form
      data-private
      onsubmit={(event) => {
        event.preventDefault();
        void save();
      }}
    >
      <Field
        label={m.address_label()}
        placeholder={m.address_label_hint()}
        maxlength={200}
        bind:value={editing.label}
      />
      <div class="pair">
        <Field label={m.address_given()} maxlength={200} bind:value={editing.given} />
        <Field label={m.address_family()} maxlength={200} bind:value={editing.family} />
      </div>
      <Field label={m.address_organization()} maxlength={200} bind:value={editing.organization} />
      <Field label={m.address_line1()} maxlength={200} bind:value={editing.line1} />
      <Field label={m.address_line2()} maxlength={200} bind:value={editing.line2} />
      <div class="pair">
        <Field label={m.address_postal()} maxlength={200} bind:value={editing.postal} />
        <Field label={m.address_city()} maxlength={200} bind:value={editing.city} />
      </div>
      <div class="pair">
        <Field label={m.address_region()} maxlength={200} bind:value={editing.region} />
        <Select
          label={m.address_country()}
          options={countries}
          value={editing.country}
          onchange={(value) => editing && (editing = { ...editing, country: value })}
        />
      </div>
      <div class="pair">
        <Field label={m.address_phone()} type="tel" maxlength={200} bind:value={editing.phone} />
        <Field label={m.address_email()} type="email" maxlength={200} bind:value={editing.email} />
      </div>
      <div class="actions">
        <Button size="compact" variant="secondary" type="button" onclick={() => (editing = null)}
          >{m.vault_cancel()}</Button
        >
        <Button size="compact" variant="primary" type="submit" disabled={busy}
          >{m.vault_save()}</Button
        >
      </div>
    </form>
  {:else}
    {#if addresses.length > 0}
      <ul>
        {#each addresses as address (address.id)}
          <li>
            <div class="main" data-private>
              <strong>{titleOf(address)}</strong>
              {#if summaryOf(address)}<span>{summaryOf(address)}</span>{/if}
            </div>
            {#if confirming === address.id}
              <Button
                size="compact"
                variant="danger"
                disabled={busy}
                onclick={() => void remove(address.id)}>{m.vault_delete_confirm()}</Button
              >
              <Button size="compact" variant="ghost" onclick={() => (confirming = null)}
                >{m.vault_cancel()}</Button
              >
            {:else}
              <IconButton
                icon={PencilEdit02Icon}
                label={m.vault_edit()}
                onclick={() => (editing = { ...address })}
              />
              <IconButton
                icon={Delete02Icon}
                label={m.vault_delete()}
                onclick={() => (confirming = address.id)}
              />
            {/if}
          </li>
        {/each}
      </ul>
    {:else}
      <p class="empty">{m.addresses_empty()}</p>
    {/if}
    <div class="add">
      <Button
        size="compact"
        variant="secondary"
        disabled={!profile}
        onclick={() => (editing = { ...EMPTY })}>{m.addresses_add()}</Button
      >
    </div>
  {/if}
  {#if failed}<p class="empty" data-tone="error" role="alert">{m.addresses_failed()}</p>{/if}
</SettingsGroup>

<style>
  form {
    display: grid;
    gap: 12px;
    padding: 14px 16px 16px;
  }

  .pair {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(12rem, 1fr));
    gap: 12px;
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }

  .add {
    padding: 4px 16px 14px;
  }

  .empty {
    margin: 0;
    padding: 12px 16px 8px;
    color: var(--color-muted);
    font-size: var(--text-label);
  }

  .empty[data-tone="error"] {
    color: var(--color-danger);
  }

  ul {
    display: grid;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    gap: 4px;
    min-height: var(--row-page);
    padding: 10px 12px 10px 16px;
  }

  .main {
    display: grid;
    flex: 1;
    gap: 2px;
    min-width: 0;
  }

  strong,
  .main span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  strong {
    color: var(--color-text);
    font-size: var(--text-page-title);
    font-weight: 500;
  }

  .main span {
    color: var(--color-muted);
    font-size: var(--text-label);
  }
</style>
