<script lang="ts">
  import type { CoverSize } from '../components/cover';
  import Icon from '../components/Icon.svelte';
  import Select from '../components/Select.svelte';
  import { m } from '../paraglide/messages';
  import { SORTS, type Sort, type View } from './state';

  /** "Ordina:", the size of the covers and the view of the Albums page. */
  let {
    sort,
    view,
    size,
    onsort,
    onview,
    onsize
  }: {
    sort: Sort;
    view: View;
    size: CoverSize;
    onsort: (sort: Sort) => void;
    onview: (view: View) => void;
    onsize: (size: CoverSize) => void;
  } = $props();

  const labels = $derived({
    added: m.albums_sort_added(),
    title: m.albums_sort_title(),
    artist: m.albums_sort_artist(),
    year: m.albums_sort_year(),
    plays: m.albums_sort_plays()
  });
  const sizes = $derived([
    { value: 'small' as const, label: m.albums_cover_small(), cells: 3 },
    { value: 'medium' as const, label: m.albums_cover_medium(), cells: 2 },
    { value: 'large' as const, label: m.albums_cover_large(), cells: 1 }
  ]);
  const views = $derived([
    { value: 'grid' as const, label: m.albums_view_grid(), icon: 'grid' as const },
    { value: 'list' as const, label: m.albums_view_list(), icon: 'list' as const }
  ]);
</script>

<div class="toolbar">
  <Select
    label={m.albums_sort()}
    items={SORTS.map((value) => ({ value, label: labels[value] }))}
    value={sort}
    onchange={(value) => onsort(value as Sort)}
  />
  {#if view === 'grid'}
    <div class="segments" role="group" aria-label={m.albums_cover_size()}>
      {#each sizes as s (s.value)}
        <button
          type="button"
          aria-label={s.label}
          title={s.label}
          aria-pressed={size === s.value}
          onclick={() => onsize(s.value)}
        >
          <!-- The covers of the size: 3×3, 2×2 or one, as in the design. -->
          <svg width="17" height="17" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
            {#each { length: s.cells * s.cells }, i (i)}
              {@const step = 18 / s.cells}
              <rect
                x={3 + (i % s.cells) * step}
                y={3 + Math.floor(i / s.cells) * step}
                width={step - (s.cells > 1 ? 1.5 : 0)}
                height={step - (s.cells > 1 ? 1.5 : 0)}
                rx="1"
              />
            {/each}
          </svg>
        </button>
      {/each}
    </div>
  {/if}
  <div class="segments">
    {#each views as v (v.value)}
      <button
        type="button"
        aria-label={v.label}
        title={v.label}
        aria-pressed={view === v.value}
        onclick={() => onview(v.value)}
      >
        <Icon name={v.icon} size={17} />
      </button>
    {/each}
  </div>
</div>

<style>
  /* The bar of the page lays the controls out (shell/ListPage.svelte). */
  .toolbar {
    display: contents;
  }

  .segments {
    display: flex;
    gap: 2px;
    padding: 3px;
    border: 1px solid var(--white-12);
    border-radius: var(--radius-full);
  }

  .segments button {
    display: grid;
    place-items: center;
    width: 40px;
    height: 38px;
    border: 0;
    border-radius: var(--radius-full);
    background: transparent;
    color: var(--text-muted);
    cursor: pointer;
  }

  .segments button:hover {
    background: var(--white-08);
  }

  .segments [aria-pressed='true'] {
    background: var(--white-14);
    color: var(--text-strong);
  }

  @media (max-width: 800px) {
    .segments button {
      width: 32px;
    }
  }
</style>
