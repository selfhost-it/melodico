<script lang="ts">
  import { ApiError } from '../../api';
  import Button from '../../components/Button.svelte';
  import Dialog from '../../components/Dialog.svelte';
  import { getLocale } from '../../paraglide/runtime';
  import { formatDuration, formatNumber, numberFormat } from '../../i18n/format';
  import { m } from '../../paraglide/messages';
  import { updateIssue, type SyncIssue } from './issues';
  import { fullTitle } from './issueText';

  let {
    item,
    onclose,
    onresolved
  }: { item: SyncIssue; onclose: () => void; onresolved: () => void } = $props();
  let open = $state(true);
  let busy = $state(false);
  let confirmed = $state(false);
  let error = $state('');
  let stale = $state(false);
  let cancel = $state<HTMLButtonElement>();

  $effect(() => {
    if (!open && !confirmed) onclose();
  });
  async function reuse() {
    if (busy || stale) return;
    busy = true;
    error = '';
    try {
      await updateIssue(item.id, 'edition');
      confirmed = true;
      open = false;
      onresolved();
    } catch (e) {
      stale = e instanceof ApiError && e.status === 409;
      error = stale ? m.sync_changed() : m.sync_action_failed();
    } finally {
      busy = false;
    }
  }
  // Compare both editions in minutes, even when only one exceeds an hour.
  function duration(ms: number) {
    return ms < 60000
      ? formatDuration(ms / 1000)
      : numberFormat(getLocale(), { style: 'unit', unit: 'minute', unitDisplay: 'short' }).format(
          Math.round(ms / 60000)
        );
  }
  const metrics = $derived([
    { field: 'tracks', label: m.nav_tracks() },
    { field: 'discs', label: m.sync_discs() },
    { field: 'duration_ms', label: m.column_duration() }
  ] as const);
</script>

<Dialog
  bind:open
  {busy}
  title={m.edition_title()}
  description={fullTitle(item)}
  closeLabel={m.close()}
  initialFocus={() => cancel}
>
  <p>{m.edition_intro()}</p>
  <table>
    <thead>
      <tr>
        <td></td><th scope="col">{m.edition_before()}</th><th scope="col">{m.edition_now()}</th>
      </tr>
    </thead>
    <tbody>
      {#each metrics as metric (metric.field)}
        <tr>
          <th scope="row">{metric.label}</th>
          {#each [item.before, item.after] as version, i (i)}
            {@const value = version?.[metric.field]}
            <td>
              {value == null
                ? '—'
                : metric.field === 'duration_ms'
                  ? duration(value)
                  : formatNumber(value)}
            </td>
          {/each}
        </tr>
      {/each}
    </tbody>
  </table>
  {#if error}<p role="alert">{error}</p>{/if}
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
      disabled={busy || stale || !item.before || !item.after}
      onclick={reuse}
    >
      {m.edition_reuse()}
    </Button>
  {/snippet}
</Dialog>

<style>
  p {
    margin: 0;
  }
  [role='alert'] {
    color: var(--danger-text);
  }
  table {
    width: 100%;
    border: 1px solid var(--white-08);
    border-radius: 14px;
    border-spacing: 0;
    font-size: var(--font-size-md);
    overflow: hidden;
  }
  th,
  td {
    padding: 12px;
    text-align: left;
    overflow-wrap: anywhere;
  }
  thead {
    background: var(--white-04);
    font-size: var(--font-size-xs);
    color: var(--text-subtle);
    text-transform: uppercase;
    letter-spacing: 0.08em;
  }
  tbody th {
    color: var(--text-muted);
    font-weight: 400;
  }
  tbody tr > * {
    border-top: 1px solid var(--white-06);
  }
  @media (max-width: 480px) {
    th,
    td {
      padding: 10px 6px;
    }
  }
</style>
