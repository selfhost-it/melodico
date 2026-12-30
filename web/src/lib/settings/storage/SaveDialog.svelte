<script lang="ts">
  import { api, body } from '../../api';
  import { formatBytes } from '../../i18n/format';
  import Button from '../../components/Button.svelte';
  import Dialog from '../../components/Dialog.svelte';
  import { m } from '../../paraglide/messages';
  import type { AccessChecks } from './access.svelte';
  import { storageChange, type Change } from './destinations';
  import { countLabel, estimateLabel, existing, explain, type Estimate } from './estimate';
  import { folderOf, statusOf } from './status';
  import StorageChoice from './StorageChoice.svelte';

  let {
    open = $bindable(false),
    access,
    changes,
    busy,
    failed,
    onsave,
    returnFocus
  }: {
    open: boolean;
    access: AccessChecks;
    changes: Change[];
    busy: boolean;
    failed: boolean;
    onsave: (existing: boolean) => void;
    returnFocus: () => HTMLElement | undefined;
  } = $props();
  const roots = $derived([...new Set(changes.map((item) => item.library))]);
  const blocked = $derived(
    roots.filter((library) => !['ok', 'partial'].includes(statusOf(access[library])))
  );
  let cancel = $state<HTMLButtonElement>();
  let estimates = $state.raw<Estimate[]>();
  let countFailed = $state(false);
  let include = $state(false);
  let attempt = $state(0);
  const total = $derived(estimates?.reduce((sum, item) => sum + item.counts.bytes, 0) ?? 0);
  const exportExisting = $derived(include && !blocked.length);

  $effect(() => {
    if (!open) return;
    const controller = new AbortController();
    const { signal } = controller;
    void attempt;
    estimates = undefined;
    include = countFailed = false;
    api
      .POST('/api/admin/library/transfer/preview', { body: storageChange(changes), signal })
      .then(body)
      .then((report) => {
        if (signal.aborted) return;
        estimates = report;
        if (!report.some((row) => existing(row.counts))) onsave(false);
      })
      .catch(() => {
        if (!signal.aborted) countFailed = true;
      });
    return () => controller.abort();
  });
</script>

<Dialog
  bind:open
  title={m.export_title()}
  description={m.export_intro()}
  closeLabel={m.close()}
  initialFocus={() => cancel}
  {returnFocus}
  {busy}
>
  {#if countFailed}
    <p role="alert">{m.export_count_failed()}</p>
    <Button onclick={() => attempt++}>{m.state_retry()}</Button>
  {:else if !estimates}
    <p role="status">{m.export_counting()}</p>
  {:else}
    <table>
      <thead>
        <tr>
          <th scope="col">{m.export_col_data()}</th><th scope="col">{m.export_col_count()}</th><th
            scope="col"
          >
            {m.export_col_space()}
          </th>
        </tr>
      </thead>
      <tbody>
        {#each estimates as row (row.category)}
          {@const details = explain(row.counts)}
          <tr>
            <th scope="row">{estimateLabel(row.category)}</th>
            <td>
              {countLabel(row)}{#if details}<small>{details}</small>{/if}
            </td>
            <td>{m.export_space({ size: formatBytes(row.counts.bytes) })}</td>
          </tr>
        {/each}
      </tbody>
      <tfoot>
        <tr>
          <td colspan="2">{m.export_total()}</td><td>
            {m.export_space({ size: formatBytes(total) })}
          </td>
        </tr>
      </tfoot>
    </table>
    {#each blocked as library (library)}
      <p role="alert">{m.export_unwritable({ folder: folderOf(library) })}</p>
    {/each}
    <fieldset disabled={busy} aria-label={m.export_title()}>
      <StorageChoice
        name="transfer"
        title={m.export_new()}
        hint={m.export_new_hint()}
        checked={!exportExisting}
        onchange={() => (include = false)}
      />
      <StorageChoice
        name="transfer"
        title={m.export_all()}
        hint={blocked.length ? m.export_all_unavailable() : m.export_all_hint()}
        checked={exportExisting}
        onchange={() => (include = true)}
        disabled={!!blocked.length}
      />
    </fieldset>
  {/if}
  {#if failed}<p role="alert">{m.save_failed()}</p>{/if}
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
      disabled={busy || !estimates || !changes.length}
      onclick={() => onsave(exportExisting)}
    >
      {exportExisting ? m.export_save() : m.settings_save()}
    </Button>
  {/snippet}
</Dialog>

<style>
  fieldset {
    display: grid;
    gap: 10px;
    border: none;
    padding: 0;
    margin: 0;
    min-width: 0;
  }
  table {
    width: 100%;
    border: 1px solid var(--white-08);
    border-radius: 14px;
    border-spacing: 0;
    table-layout: fixed;
    font-size: var(--font-size-md);
    overflow: hidden;
  }
  th,
  td {
    padding: 12px;
    text-align: left;
    overflow-wrap: anywhere;
  }
  thead th {
    font-size: var(--font-size-xs);
    letter-spacing: 0.08em;
    background: var(--white-04);
    text-transform: uppercase;
    color: var(--text-subtle);
  }
  tbody th,
  small {
    color: var(--text-muted);
    font-weight: 400;
  }
  small {
    display: block;
    margin-top: 3px;
  }
  tbody tr > *,
  tfoot td {
    border-top: 1px solid var(--white-06);
  }
  th:last-child,
  td:last-child {
    width: 28%;
    text-align: right;
  }
  tfoot td {
    font-weight: 600;
  }
  p {
    margin: 0;
  }
  [role='alert'] {
    color: var(--danger-text);
  }
  @media (max-width: 480px) {
    th,
    td {
      padding: 10px 6px;
    }
    thead th {
      letter-spacing: normal;
    }
  }
</style>
