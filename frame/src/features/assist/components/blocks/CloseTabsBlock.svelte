<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import Button from "$shared/ui/Button";
  import type {
    PageAssistClosingV1,
    PageAssistDecisionV1,
    PageAssistStepStateV1,
  } from "$shared/ipc/bindings";
  import "../assist.css";

  let {
    tabs,
    state: status,
    inert,
    ondecide,
  }: {
    tabs: readonly PageAssistClosingV1[];
    state: PageAssistStepStateV1;
    /** The reply no longer waits: the list stays readable, without its answers. */
    inert: boolean;
    ondecide: (decision: PageAssistDecisionV1) => Promise<boolean>;
  } = $props();

  const title = $derived(status === "done" ? m.assist_close_done() : m.assist_close_title());

  let answered = $state(false);
  let failed = $state(false);
  async function decide(decision: PageAssistDecisionV1) {
    if (answered) return;
    answered = true;
    failed = false;
    try {
      failed = !(await ondecide(decision));
    } catch {
      failed = true;
    }
    if (failed) answered = false;
  }
</script>

<section class="assist-card" aria-label={title}>
  <h4>{title}</h4>
  <ul>
    {#each tabs as tab, index (index)}
      <li>
        <span class="title">{tab.title}</span>
        {#if tab.host && tab.host !== tab.title}<span class="host">{tab.host}</span>{/if}
      </li>
    {/each}
  </ul>
  {#if status === "confirm" && !inert}
    <p>{m.assist_close_hint()}</p>
    {#if failed}<p role="alert">{m.assist_decision_failed()}</p>{/if}
    <div class="assist-actions">
      <Button variant="primary" size="compact" disabled={answered} onclick={() => decide("approve")}
        >{m.assist_close_approve()}</Button
      >
      <Button variant="ghost" size="compact" disabled={answered} onclick={() => decide("decline")}
        >{m.assist_decline()}</Button
      >
    </div>
  {:else if status === "done"}
    <p>{m.assist_close_hint()}</p>
  {:else if status === "declined"}
    <p>{m.assist_step_declined()}</p>
  {:else if status === "failed"}
    <p>{m.assist_step_failed()}</p>
  {/if}
</section>

<style>
  ul {
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-block-size: 220px;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }

  li {
    display: flex;
    flex-direction: column;
    min-inline-size: 0;
    font-size: 13px;
    line-height: 18px;
  }

  .title,
  .host {
    overflow: hidden;
    text-overflow: ellipsis;
    unicode-bidi: plaintext;
    white-space: nowrap;
  }

  .title {
    color: var(--color-text);
  }

  .host {
    color: var(--color-muted);
    font-size: 12.5px;
    line-height: 17px;
  }
</style>
