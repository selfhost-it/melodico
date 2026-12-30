<script lang="ts">
  import { api, body } from '../../api';
  import Button from '../../components/Button.svelte';
  import Dialog from '../../components/Dialog.svelte';
  import { formatNumber } from '../../i18n/format';
  import { m } from '../../paraglide/messages';
  import { destinationName } from '../storage/destinations';
  import type { Plan } from './batch';

  let {
    open = $bindable(false),
    busy,
    enabled,
    returnFocus,
    onreview,
    onstart
  }: {
    open: boolean;
    busy: boolean;
    enabled: boolean;
    returnFocus: () => HTMLElement | undefined;
    onreview: (plan: Plan) => void;
    onstart: (revision: string) => void;
  } = $props();

  let cancel = $state<HTMLButtonElement>();
  let plan = $state.raw<Plan>();
  let failed = $state(false);

  // The full check can involve a slow network drive. Closing the dialog
  // abandons it, and even a late reply cannot confirm a later selection.
  $effect(() => {
    if (!open) return;
    plan = undefined;
    failed = false;
    const controller = new AbortController();
    const { signal } = controller;
    void api
      .GET('/api/admin/lyrics/batch', { signal })
      .then(body)
      .then((result) => {
        if (signal.aborted) return;
        plan = result;
        onreview(result);
      })
      .catch(() => {
        if (!signal.aborted) failed = true;
      });
    return () => controller.abort();
  });
</script>

<Dialog
  bind:open
  title={m.batch_confirm_title()}
  closeLabel={m.close()}
  initialFocus={() => cancel}
  {returnFocus}
  {busy}
>
  {#if failed || !enabled || plan?.enabled === false}
    <p role="alert">{m.batch_failed()}</p>
  {:else if !plan}
    <p role="status">{m.batch_checking()}</p>
  {:else if !plan.counts.todo}
    <p role="status">{m.batch_none()}</p>
  {:else}
    <div class="notice">
      <p role="status">{m.batch_sends({ count: formatNumber(plan.counts.todo) })}</p>
      <ul>
        <li>{m.batch_send_1()}</li>
        <li>{m.batch_send_2()}</li>
        <li>{m.batch_send_3()}</li>
      </ul>
      <p>{m.batch_not_sent()} {m.batch_privacy()}</p>
    </div>
    <p class="info">{m.batch_saves({ destination: destinationName('music', plan.storage) })}</p>
    <p class="hint">{m.batch_rights()}</p>
  {/if}
  {#snippet footer()}
    <button
      class="btn btn-secondary"
      type="button"
      disabled={busy}
      bind:this={cancel}
      onclick={() => (open = false)}
    >
      {m.cancel()}
    </button>
    <Button
      variant="primary"
      disabled={busy || !enabled || !plan?.enabled || !plan.counts.todo}
      onclick={() => plan && onstart(plan.revision)}
    >
      {m.batch_start()}
    </Button>
  {/snippet}
</Dialog>

<style>
  p,
  ul {
    margin: 0;
    color: var(--text-2);
  }
  .notice {
    display: grid;
    gap: var(--space-2);
  }
  ul {
    padding-inline-start: var(--space-5);
  }
  .info {
    border-radius: var(--radius-lg);
    padding: var(--space-3);
    background: var(--white-06);
  }
  .hint {
    color: var(--text-muted);
    font-size: var(--font-size-sm);
  }
  [role='alert'] {
    color: var(--danger-text);
  }
</style>
