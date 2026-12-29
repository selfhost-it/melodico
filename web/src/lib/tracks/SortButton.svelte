<script lang="ts">
  import Icon from '../components/Icon.svelte';
  import { m } from '../paraglide/messages';
  import { directionLabel, nextSorting, type Sort, type Sorting } from './columns';

  /**
   * A column header that sorts the table: its name says what a click does, "Ordina per
   * titolo, dalla A alla Z"; the arrow shows the current direction.
   */
  let {
    sort,
    label,
    sorting,
    onsort
  }: { sort: Sort; label: string; sorting: Sorting; onsort: (sorting: Sorting) => void } = $props();

  const on = $derived(sorting.sort === sort);
  const next = $derived(nextSorting(sorting, sort));
  const icon = $derived(
    !on ? 'chevrons-up-down' : sorting.order === 'asc' ? 'chevron-up' : 'chevron-down'
  );
</script>

<button
  type="button"
  class="sort"
  class:on
  aria-pressed={on}
  aria-label={m.tracks_sort({
    column: label.toLocaleLowerCase(),
    direction: directionLabel(next)
  })}
  onclick={() => onsort(next)}
>
  <span>{label}</span><Icon name={icon} size={14} />
</button>

<style>
  .sort {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
    max-width: 100%;
    min-height: 32px;
    padding: 0;
    border: 0;
    background: transparent;
    color: inherit;
    font: inherit;
    letter-spacing: inherit;
    text-transform: inherit;
    cursor: pointer;
  }

  .sort:hover,
  .sort.on {
    color: var(--text);
  }

  .sort span {
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .sort :global(svg) {
    flex: none;
    opacity: 0.6;
  }

  .sort.on :global(svg) {
    color: var(--accent);
    opacity: 1;
  }
</style>
