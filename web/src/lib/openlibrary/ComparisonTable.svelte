<script lang="ts">
  import { watchClipping } from '../components/clipped';
  import { outcomeLabel } from '../deezer/deezer';
  import { m } from '../paraglide/messages';
  import type { Preview } from './openlibrary';
  let { fields }: { fields: Preview['fields'] } = $props();
  const names = {
    authors: m.openlibrary_field_authors,
    year: m.openlibrary_field_year,
    description: m.openlibrary_field_description
  };
  const keys = ['file', 'provider'] as const;
  const columns = { file: m.openlibrary_col_file, provider: m.openlibrary_col_provider };
  let expanded = $state(false);
  let clipped = $state(false);
  let table = $state<HTMLTableElement>();

  $effect(() => {
    if (!table || expanded) return;
    return watchClipping(Array.from(table.querySelectorAll('.plot')), (value) => (clipped = value));
  });
</script>

<table bind:this={table}>
  <caption>{m.openlibrary_compare()}</caption>
  <thead>
    <tr>
      <th scope="col">{m.openlibrary_col_field()}</th>
      <th scope="col">{columns.file()}</th>
      <th scope="col">{columns.provider()}</th>
      <th scope="col">{m.openlibrary_col_result()}</th>
    </tr>
  </thead>
  <tbody>
    {#each fields as row (row.field)}
      <tr>
        <th scope="row">
          {names[row.field]()}
          {#if row.field === 'description' && clipped}
            <button type="button" aria-expanded={expanded} onclick={() => (expanded = !expanded)}>
              {expanded ? m.openlibrary_show_less() : m.openlibrary_show_all()}
            </button>
          {/if}
        </th>
        {#each keys as key (key)}
          {@const value = row[key]}
          <td>
            <span aria-hidden="true">{columns[key]()}</span>
            <div class:empty={!value} class:plot={row.field === 'description'} class:expanded>
              {value || m.openlibrary_value_empty()}
            </div>
          </td>
        {/each}
        <td>
          <span aria-hidden="true">{m.openlibrary_col_result()}</span><strong>
            {outcomeLabel(row.outcome)}
          </strong>
        </td>
      </tr>
    {/each}
  </tbody>
</table>

<style>
  table {
    width: 100%;
    border-collapse: collapse;
    table-layout: fixed;
    font-size: var(--font-size-md);
    color: var(--text-2);
    overflow-wrap: anywhere;
  }
  caption {
    text-align: left;
    font-size: var(--font-size-base);
    font-weight: 600;
    color: var(--text);
    padding: 10px 0;
  }
  td,
  th {
    padding: 12px 10px;
    text-align: left;
    vertical-align: top;
    border-bottom: 1px solid var(--white-12);
  }
  th:first-child,
  th:last-child {
    width: 16%;
  }
  th,
  strong {
    color: var(--text);
  }
  thead th,
  .empty,
  td span {
    color: var(--text-muted);
  }
  td span {
    display: none;
  }
  .plot {
    white-space: pre-line;
  }
  .plot:not(.expanded) {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 4;
    line-clamp: 4;
    overflow: hidden;
  }
  button {
    display: block;
    color: var(--accent);
    border: 0;
    background: none;
    font: inherit;
    cursor: pointer;
    min-height: 44px;
    padding: 0;
  }
  @media (max-width: 760px) {
    table,
    caption,
    tbody,
    tr,
    th,
    td {
      display: block;
    }
    thead {
      position: absolute;
      width: 1px;
      height: 1px;
      overflow: hidden;
      clip-path: inset(50%);
    }
    tr {
      border: 1px solid var(--white-12);
      border-radius: 14px;
      padding: 12px;
      margin-bottom: 10px;
    }
    th:first-child {
      width: auto;
    }
    td,
    th {
      border: 0;
      padding: 6px 0;
    }
    td span {
      display: block;
      font-size: var(--font-size-sm);
    }
  }
</style>
