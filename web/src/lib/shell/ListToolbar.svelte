<script lang="ts" generics="Sort extends string">
  import type { Snippet } from 'svelte';
  import type { CoverSize } from '../components/cover';
  import Icon from '../components/Icon.svelte';
  import Select from '../components/Select.svelte';
  import { m } from '../paraglide/messages';
  type View = 'grid' | 'list';

  let {
    sorts,
    sort,
    view,
    size,
    sortControl,
    sortLabel,
    viewLabel,
    onsort,
    onview,
    onsize
  }: {
    sorts: { value: Sort; label: string }[];
    sort: Sort;
    view: View;
    size?: CoverSize;
    sortControl?: Snippet<[{ value: Sort; label: string }[], Sort, (sort: Sort) => void]>;
    sortLabel?: string;
    viewLabel?: string;
    onsort: (sort: Sort) => void;
    onview: (view: View) => void;
    onsize?: (size: CoverSize) => void;
  } = $props();

  // Portraits have fixed sizes and expose the sort choices as buttons on wide screens.
  const portraits = $derived(size === undefined);
  const sizes = $derived([
    { value: 'small' as const, label: m.albums_cover_small(), cells: 3 },
    { value: 'medium' as const, label: m.albums_cover_medium(), cells: 2 },
    { value: 'large' as const, label: m.albums_cover_large(), cells: 1 }
  ]);
  const views = $derived([
    { value: 'grid' as const, label: portraits ? m.view_grid() : m.albums_view_grid() },
    { value: 'list' as const, label: portraits ? m.view_list() : m.albums_view_list() }
  ]);
</script>

<div class="toolbar">
  {#if sortControl}
    {@render sortControl(sorts, sort, onsort)}
  {:else}
    <div class="sort-select" class:portraits>
      <Select
        label={sortLabel ?? m.albums_sort()}
        items={sorts}
        value={sort}
        onchange={(value) => onsort(value as Sort)}
      />
    </div>
  {/if}
  {#if portraits}
    <div class="portrait-controls sorts" role="group" aria-label={sortLabel}>
      {#each sorts as option (option.value)}
        <button
          type="button"
          aria-pressed={sort === option.value}
          onclick={() => onsort(option.value)}
        >
          {option.label}
        </button>
      {/each}
    </div>
  {:else if view === 'grid'}
    <div class="segments" role="group" aria-label={m.albums_cover_size()}>
      {#each sizes as s (s.value)}
        <button
          type="button"
          aria-label={s.label}
          title={s.label}
          aria-pressed={size === s.value}
          onclick={() => onsize?.(s.value)}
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
  <div
    class={portraits ? 'portrait-controls' : 'segments'}
    role={viewLabel ? 'group' : undefined}
    aria-label={viewLabel}
  >
    {#each views as v (v.value)}
      <button
        type="button"
        class:icon={portraits}
        aria-label={v.label}
        title={portraits ? undefined : v.label}
        aria-pressed={view === v.value}
        onclick={() => onview(v.value)}
      >
        <Icon name={v.value} size={portraits ? 18 : 17} />
      </button>
    {/each}
  </div>
</div>

<style>
  /* The bar of the page lays the controls out (shell/ListPage.svelte). */
  .toolbar,
  .sort-select {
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

  .portrait-controls {
    display: flex;
    gap: 2px;
    padding: 4px;
    border: 1px solid var(--white-08);
    border-radius: var(--radius-full);
  }

  .portrait-controls button {
    min-height: 36px;
    padding: 0 var(--space-4);
    border: 0;
    border-radius: var(--radius-full);
    background: none;
    color: var(--text-2);
    font: inherit;
    font-size: var(--font-size-md);
    font-weight: 600;
    cursor: pointer;
  }

  .portrait-controls .icon {
    display: grid;
    place-items: center;
    width: 36px;
    padding: 0;
  }

  .portrait-controls button[aria-pressed='true'] {
    background: var(--text);
    color: var(--bg);
  }

  .sort-select.portraits {
    display: none;
  }

  @media (max-width: 800px) {
    .sorts {
      display: none;
    }

    .sort-select.portraits {
      display: contents;
    }
  }
</style>
