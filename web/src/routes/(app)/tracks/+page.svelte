<script lang="ts">
  import { createQuery } from '@tanstack/svelte-query';
  import { can } from '../../../lib/actions/actions';
  import { api, keys } from '../../../lib/api';
  import { m } from '../../../lib/paraglide/messages';
  import { appPlayer } from '../../../lib/player/app';
  import Page from '../../../lib/shell/Page.svelte';
  import PageState from '../../../lib/shell/PageState.svelte';
  import { meQuery, prefsQuery, savePrefs } from '../../../lib/shell/session';
  import { defaultColumns, type Sorting } from '../../../lib/tracks/columns';
  import { noFilters, queryOf, statuses, type Filters } from '../../../lib/tracks/filters';
  import { trackCount, trackList } from '../../../lib/tracks/queries';
  import { noSelection, type Selection } from '../../../lib/tracks/selection';
  import SelectionBar from '../../../lib/tracks/SelectionBar.svelte';
  import TrackFilters from '../../../lib/tracks/TrackFilters.svelte';
  import TracksHeader from '../../../lib/tracks/TracksHeader.svelte';
  import TracksTable from '../../../lib/tracks/TracksTable.svelte';

  // The Tracks page: every track of the library in a virtual table, loaded
  // 500 at a time as the user scrolls.
  const prefs = prefsQuery();
  // A listener rates, adds favorites and disables nothing: none of it shows.
  const me = meQuery();
  const contribute = $derived(can(me.data).contribute);
  const chosen = $derived(prefs.data?.tracks_columns ?? defaultColumns);
  let filters: Filters = $state({ ...noFilters });
  let sorting: Sorting = $state({ sort: 'artist', order: 'asc' });
  let selection: Selection = $state.raw(noSelection);

  const list = trackList(() => ({ ...queryOf(filters), ...sorting }));
  const rows = $derived(list.data?.pages.flatMap((page) => page.items) ?? []);
  const total = $derived(list.data?.pages[0]?.total ?? 0);
  const picked = $derived(selection.ids.size ? rows.filter((t) => selection.ids.has(t.id)) : []);
  const counted = statuses.map(
    (status) => [status, trackCount(() => queryOf(filters, status))] as const
  );
  const counts = $derived(
    Object.fromEntries(counted.map(([status, count]) => [status, count.data]))
  );
  const favorites = trackCount(() => ({ favorites: true }));
  const summary = createQuery(() => ({
    queryKey: [...keys.library, 'summary'],
    queryFn: async () => (await api.GET('/api/library/summary')).data!
  }));
  const genres = createQuery(() => ({
    queryKey: keys.genres,
    queryFn: async () => (await api.GET('/api/genres')).data!
  }));

  function more() {
    if (list.hasNextPage && !list.isFetchingNextPage) void list.fetchNextPage();
  }

  // shortcut: "Riproduci" and "Casuale" queue the first 500 tracks loaded, not the whole list.
  const QUEUE = 500;
  function playAll(shuffle: boolean) {
    const player = appPlayer();
    const tracks = rows.slice(0, QUEUE);
    player.setShuffle(shuffle);
    player.play(tracks, shuffle ? Math.floor(Math.random() * tracks.length) : 0);
  }
</script>

<Page title={m.nav_tracks()}>
  <TracksHeader
    summary={summary.data}
    favorites={favorites.data}
    {contribute}
    onplay={() => playAll(false)}
    onshuffle={() => playAll(true)}
  />
  <section aria-label={m.tracks_list()}>
    <!-- The selection bar of the Tracks page takes the place of the filters while tracks are selected. -->
    {#if picked.length}
      <SelectionBar tracks={picked} onclear={() => (selection = noSelection)} />
    {:else}
      <TrackFilters
        {filters}
        {counts}
        genres={genres.data ?? []}
        {contribute}
        onchange={(next) => (filters = next)}
      />
    {/if}
    <PageState
      loading={list.isPending}
      error={list.isError}
      empty={total === 0}
      emptyIcon="track"
      emptyTitle={m.tracks_empty()}
      onretry={() => list.refetch()}
    >
      <div class="table">
        <TracksTable
          {rows}
          {chosen}
          {sorting}
          {selection}
          onsort={(next) => {
            sorting = next;
            // The rows move: a range starts again from the next click.
            selection = { ids: selection.ids, anchor: null };
          }}
          onselect={(next) => (selection = next)}
          oncolumns={(tracks_columns) => void savePrefs({ tracks_columns })}
          onend={more}
        />
      </div>
      <p class="shown num">{m.tracks_shown({ shown: rows.length, total })}</p>
    </PageState>
  </section>
</Page>

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  .table {
    /* Leave room for the sticky headings, the row count and the bottom padding of main. */
    height: max(9rem, calc(100dvh - var(--covered) - 6rem));
  }

  .shown {
    margin: 0;
    color: var(--text-muted);
    font-size: var(--font-size-sm);
  }
</style>
