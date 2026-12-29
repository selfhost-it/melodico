<script lang="ts">
  import { m } from '../paraglide/messages';
  import { fieldLabel, outcomeLabel, valueOf, type Preview } from './deezer';

  let {
    preview,
    busy,
    tracks
  }: {
    preview?: Preview;
    busy: boolean;
    tracks?: string;
  } = $props();
</script>

<table aria-busy={busy}>
  <caption class="visually-hidden">{m.deezer_compare()}</caption>
  <thead>
    <tr>
      <th scope="col">{m.deezer_col_field()}</th>
      <th scope="col">{m.deezer_col_file()}</th>
      <th scope="col">{m.deezer_col_deezer()}</th>
      <th scope="col">{m.deezer_col_result()}</th>
    </tr>
  </thead>
  <tbody>
    {#each preview?.fields ?? [] as row (row.field)}
      {@const file = valueOf(row.field, row.file)}
      {@const deezer = valueOf(row.field, row.deezer)}
      <tr>
        <th scope="row">{fieldLabel(row.field)}</th>
        {#if row.field === 'track_count' && tracks}
          <td colspan="3" class="line">{tracks}</td>
        {:else}
          <td class={{ empty: !file }}>{file ?? m.deezer_value_empty()}</td>
          <td class={['deezer', { empty: !deezer }]}>{deezer ?? m.deezer_value_empty()}</td>
          <td>
            <span class={['outcome', row.outcome]}>{outcomeLabel(row.outcome)}</span>
            {#if row.result !== row.file && (row.result !== row.deezer || !row.result)}
              <span class="result">{valueOf(row.field, row.result) ?? m.deezer_value_empty()}</span>
            {/if}
          </td>
        {/if}
      </tr>
    {:else}
      <tr><td colspan="4" class="empty">{m.deezer_comparing()}</td></tr>
    {/each}
  </tbody>
</table>

<style>
  table {
    width: 100%;
    border: 1px solid var(--white-08);
    border-radius: 14px;
    border-spacing: 0;
    table-layout: fixed;
    font-size: var(--font-size-md);
  }

  th,
  td {
    height: 44px;
    padding: 0 6px;
    overflow: hidden;
    text-align: left;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  th:first-child,
  td:first-child {
    width: 120px;
    padding-left: 14px;
  }

  th:last-child,
  td:last-child {
    width: 120px;
    padding-right: 14px;
  }

  thead th {
    height: 38px;
    background: var(--white-04);
    color: var(--text-subtle);
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: 0.14em;
    text-transform: uppercase;
  }

  tbody th {
    color: var(--text-muted);
    font-weight: 400;
  }

  tbody tr > * {
    border-top: 1px solid var(--white-06);
  }

  td {
    color: var(--text-2);
  }

  td.deezer {
    color: var(--text);
    font-weight: 600;
  }

  td.line {
    white-space: normal;
  }

  td.empty {
    color: var(--text-subtle);
    font-weight: 400;
  }

  .result {
    display: block;
    margin-top: 4px;
    white-space: normal;
    overflow-wrap: anywhere;
  }

  .outcome {
    padding: 2px 9px;
    border-radius: 999px;
    background: var(--white-06);
    color: var(--text-2);
    font-size: var(--font-size-xs);
    font-weight: 700;
  }

  .outcome.same {
    color: var(--text-muted);
  }

  .outcome.replaced,
  .outcome.added {
    background: var(--accent);
    color: var(--on-accent);
  }
</style>
