<script lang="ts">
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import type { components } from '../api/schema';
  import Button from '../components/Button.svelte';
  import Chip from '../components/Chip.svelte';
  import Select from '../components/Select.svelte';
  import { m } from '../paraglide/messages';
  import type { Sorting } from './columns';
  import { smartDraft } from './draft';
  import { writeState } from './state';
  import { decades, statusesFor, type Filters, type QualityClass, type Status } from './filters';

  type Genre = components['schemas']['Genre'];

  /**
   * The filters of the Tracks page: the status chips with their counts, then genre, decade and quality.
   * `onchange` gets the filters with one of them changed. A listener (`contribute` false) has no
   * favorites or ratings to filter by.
   */
  let {
    filters,
    sorting,
    invalid,
    counts,
    genres,
    contribute,
    onchange
  }: {
    filters: Filters;
    sorting: Sorting;
    invalid: boolean;
    contribute: boolean;
    counts: Partial<Record<Status, number>>;
    genres: readonly Genre[];
    onchange: (filters: Filters) => void;
  } = $props();

  const draft = $derived(smartDraft(filters, sorting));
  const reason = $derived(
    invalid || draft.kind === 'invalid'
      ? m.tracks_smart_invalid()
      : draft.kind === 'disabled'
        ? m.tracks_smart_disabled()
        : ''
  );
  function openEditor() {
    if (reason || draft.kind !== 'ready' || !contribute) return;
    // eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved, with its query
    void goto(resolve('/(app)/playlists/new-smart') + writeState({ filters, sorting }));
  }

  const statusLabel: Record<Status, () => string> = {
    all: m.tracks_status_all,
    favorites: m.tracks_status_favorites,
    rated: m.tracks_status_rated,
    unplayed: m.tracks_status_unplayed,
    disabled: m.tracks_status_disabled
  };

  // Select items need a value: 'all' stands for no filter.
  const ALL = 'all';
  const genreItems = $derived([
    { value: ALL, label: m.tracks_genre_all() },
    ...genres.map((g) => ({ value: String(g.id), label: g.name }))
  ]);
  const yearItems = $derived([
    { value: ALL, label: m.tracks_year_all() },
    ...decades(new Date().getFullYear()).map((d) => ({ value: String(d), label: `${d}–${d + 9}` }))
  ]);
  const qualityItems = $derived([
    { value: ALL, label: m.tracks_quality_all() },
    { value: 'hires', label: m.tracks_quality_hires() },
    { value: 'lossless', label: m.tracks_quality_lossless() },
    { value: 'lossy', label: m.tracks_quality_lossy() }
  ]);
  const number = (value: string) => (value === ALL ? null : Number(value));
</script>

<div class="filters">
  <div class="chips" role="group" aria-label={m.tracks_filter_status()}>
    {#each statusesFor(contribute) as status (status)}
      <Chip
        pressed={filters.status === status}
        count={counts[status]}
        onclick={() => onchange({ ...filters, status })}
      >
        {statusLabel[status]()}
      </Chip>
    {/each}
  </div>
  <Select
    label={m.tracks_genre()}
    items={genreItems}
    value={String(filters.genre ?? ALL)}
    onchange={(v) => onchange({ ...filters, genre: number(v) })}
  />
  <Select
    label={m.tracks_year()}
    items={yearItems}
    value={String(filters.decade ?? ALL)}
    onchange={(v) => onchange({ ...filters, decade: number(v) })}
  />
  <Select
    label={m.tracks_quality()}
    items={qualityItems}
    value={filters.quality ?? ALL}
    onchange={(v) => onchange({ ...filters, quality: v === ALL ? null : (v as QualityClass) })}
  />
  {#if contribute && draft.kind !== 'empty'}
    <Button
      class="smart"
      icon="smart"
      disabled={!!reason}
      aria-describedby={reason ? 'smart-reason' : undefined}
      onclick={openEditor}
    >
      {m.tracks_smart_save()}
    </Button>
  {/if}
  {#if contribute && reason}<span id="smart-reason" role="status">{reason}</span>{/if}
</div>

<style>
  .filters,
  .chips {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
  }

  .filters {
    gap: var(--space-3);
  }
  .filters :global(.smart) {
    max-width: 100%;
    white-space: normal;
  }
  #smart-reason {
    color: var(--text-2);
    font-size: var(--font-size-sm);
  }
</style>
