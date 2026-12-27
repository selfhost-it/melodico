<script lang="ts">
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { page } from '$app/state';
  import { BitsConfig } from 'bits-ui';
  import { createQuery } from '@tanstack/svelte-query';
  import { can, shuffleTracks } from '../../../lib/actions/actions';
  import { api, keys } from '../../../lib/api';
  import { m } from '../../../lib/paraglide/messages';
  import { appPlayer } from '../../../lib/player/app';
  import Page from '../../../lib/shell/Page.svelte';
  import PageState from '../../../lib/shell/PageState.svelte';
  import { meQuery, prefsQuery, savePrefs } from '../../../lib/shell/session';
  import { defaultColumns } from '../../../lib/tracks/columns';
  import { queryOf, statuses, statusesFor, type Status } from '../../../lib/tracks/filters';
  import {
    drawTracks,
    trackCount,
    trackList,
    watchHiddenUnplayed
  } from '../../../lib/tracks/queries';
  import { TrackRows } from '../../../lib/tracks/rows';
  import { noSelection, type Selection } from '../../../lib/tracks/selection';
  import {
    defaultSorting,
    readState,
    writeState,
    type TrackState
  } from '../../../lib/tracks/state';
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
  const music = $derived(me.isSuccess && me.data.libraries.includes('music'));
  const chosen = $derived(prefs.data?.tracks_columns ?? defaultColumns);
  const address = $derived(readState(page.url.searchParams));
  const filters = $derived(address.filters);
  const sorting = $derived(address.sorting);

  function set(change: Partial<TrackState>, replace = false) {
    const search = writeState({ ...address, ...change });
    // eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved, with its query
    void goto(resolve('/(app)/tracks') + search, { reset: false, replace });
  }
  let selection: Selection = $state.raw(noSelection);
  const owner = $derived(me.data?.id);
  $effect(() => {
    if (owner !== undefined) return () => (selection = noSelection);
  });

  const checking = $derived(me.fetchStatus !== 'idle');
  const visible = $derived(statusesFor(contribute));
  const hiddenStatus = $derived(!visible.includes(filters.status));
  const hiddenSort = $derived(!contribute && sorting.sort === 'rating');
  $effect(() => {
    if (!me.isSuccess || checking || (!hiddenStatus && !hiddenSort)) return;
    // Back must skip the inaccessible URL, but still revisit filters the user chose.
    set(
      {
        filters: hiddenStatus ? { ...filters, status: 'all' } : filters,
        sorting: hiddenSort ? defaultSorting : sorting
      },
      true
    );
  });

  // Do not fetch a hidden filter or sort while the controls reset after a role change.
  const allowed = () => music && !checking && !hiddenStatus && !hiddenSort;
  const list = trackList(() => ({ ...queryOf(filters), ...sorting }), allowed);
  const rows = $derived(new TrackRows(list.data?.pages ?? []));
  const total = $derived(list.data?.pages[0]?.total ?? 0);
  const picked = $derived(rows.selected(selection.ids));
  const summary = createQuery(() => ({
    enabled: allowed(),
    queryKey: [...keys.library, 'summary'],
    queryFn: async ({ signal }) => (await api.GET('/api/library/summary', { signal })).data!
  }));
  const genres = createQuery(() => ({
    enabled: allowed(),
    queryKey: keys.genres,
    queryFn: async ({ signal }) => (await api.GET('/api/genres', { signal })).data!
  }));

  // The unfiltered and genre-only All totals are already in the header or the genre list.
  const fromLibrary = $derived(filters.decade === null && filters.quality === null);
  const global = $derived(fromLibrary && filters.genre === null);
  const favorites = trackCount(
    () => ({ favorites: true }),
    () => allowed() && contribute
  );

  $effect(() => {
    if (picked.length) return watchHiddenUnplayed(queryOf(filters, 'unplayed'));
  });

  function needsCount(status: Status) {
    if (!allowed() || picked.length || !visible.includes(status)) return false;
    if (status === 'all' && fromLibrary) return false;
    if (status === 'favorites' && global) return false;
    return filters.status !== status || !list.isPending;
  }

  const counted = statuses.map((status) => {
    const count = trackCount(
      () => queryOf(filters, status),
      () => needsCount(status),
      () => (filters.status === status ? list.data?.pages[0]?.total : undefined)
    );
    return [status, count] as const;
  });
  const counts = $derived.by(() => {
    const result = Object.fromEntries(counted.map(([status, count]) => [status, count.data]));
    if (fromLibrary) {
      // A scan can remove the last track of the selected genre.
      const overview = global
        ? summary.data?.tracks
        : genres.data && (genres.data.find((g) => g.id === filters.genre)?.track_count ?? 0);
      result.all = filters.status === 'all' ? (list.data?.pages[0]?.total ?? overview) : overview;
    }
    if (global) result.favorites = favorites.data;
    return result;
  });

  function more() {
    if (list.hasNextPage && !list.isFetching) void list.fetchNextPage({ cancelRefetch: false });
  }

  // shortcut: "Riproduci" queues the first 500 tracks of the list and "Casuale" 500 drawn from all of it;
  // a longer queue only weighs on its sync.
  const QUEUE = 500;
</script>

<!-- Menus and dialogs normally mount under body, outside the inert view. -->
<div id="track-overlays" inert={checking} hidden={checking}></div>
<BitsConfig defaultPortalTo="#track-overlays">
  <Page title={m.nav_tracks()}>
    <PageState
      loading={checking && !list.data}
      error={me.isError}
      empty={!music}
      emptyTitle={m.api_forbidden_library()}
      onretry={() => me.refetch()}
    >
      <!-- Hide the old view during a reconnect without losing its scroll position.
         A rights change also clears the queries, removing the rows altogether. -->
      <div inert={checking} class:checking>
        <TracksHeader
          summary={summary.data}
          favorites={favorites.data}
          {contribute}
          onplay={() => appPlayer().play(rows.slice(0, QUEUE))}
          onshuffle={() => void shuffleTracks(drawTracks({ ...queryOf(filters), ...sorting }))}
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
              {sorting}
              invalid={address.invalid}
              onchange={(next) => set({ filters: next })}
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
                picked={picked.length}
                onsort={(next) => {
                  set({ sorting: next });
                  // The rows move: a range starts again from the next click.
                  selection = { ids: selection.ids, anchor: null };
                }}
                onselect={(next) => (selection = next)}
                oncolumns={(tracks_columns) => void savePrefs({ tracks_columns })}
                onend={list.isFetching || !allowed() ? undefined : more}
              />
            </div>
            <p class="shown num">{m.tracks_shown({ shown: rows.length, total })}</p>
          </PageState>
        </section>
      </div>
    </PageState>
  </Page>
</BitsConfig>

<style>
  .checking {
    visibility: hidden;
  }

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
