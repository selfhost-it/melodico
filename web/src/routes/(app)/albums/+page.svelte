<script lang="ts">
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { page } from '$app/state';
  import { createInfiniteQuery, createQuery } from '@tanstack/svelte-query';
  import AlbumCard from '../../../lib/albums/AlbumCard.svelte';
  import AlbumMenu from '../../../lib/albums/AlbumMenu.svelte';
  import AlbumTable from '../../../lib/albums/AlbumTable.svelte';
  import { currentAlbum, nowOf } from '../../../lib/albums/now';
  import {
    SORTS,
    indexName,
    readState,
    writeState,
    type AlbumsState
  } from '../../../lib/albums/state';
  import { api, keys } from '../../../lib/api';
  import { coverColumns } from '../../../lib/components/cover';
  import { formatHours, formatNumber } from '../../../lib/i18n/format';
  import { m } from '../../../lib/paraglide/messages';
  import ListPage from '../../../lib/shell/ListPage.svelte';
  import ListSummary from '../../../lib/shell/ListSummary.svelte';
  import ListFilters from '../../../lib/shell/ListFilters.svelte';
  import ListToolbar from '../../../lib/shell/ListToolbar.svelte';
  import PageState from '../../../lib/shell/PageState.svelte';
  import { meQuery, prefsQuery, savePrefs, serverQuery } from '../../../lib/shell/session';
  import AlphabetIndex from '../../../lib/virtual/AlphabetIndex.svelte';
  import { firstIndexByLetter, letterOf } from '../../../lib/virtual/letters';
  import VirtualGrid from '../../../lib/virtual/VirtualGrid.svelte';

  // The Albums page: sort, genre and view in the address, the view and the
  // size of the covers in the preferences.
  const me = meQuery();
  const prefs = prefsQuery();
  const server = serverQuery();
  // Deezer on or off: "Cerca metadati" in the menu of each album.
  const features = $derived(server.data?.features);
  const query = $derived(readState(page.url.searchParams));
  const view = $derived(query.view ?? prefs.data?.album_view ?? 'grid');
  const size = $derived(prefs.data?.cover_size ?? 'medium');

  function set(change: Partial<AlbumsState>) {
    const search = writeState({ ...query, ...change });
    // eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved, with its query
    void goto(resolve('/(app)/albums') + search, { reset: false });
  }

  // Every page of the list, one after the other: the letter index needs them all (8,000 albums
  // are 16 pages of 500). Fresh for 5 minutes, so a focus or a quick return to the page does not reload
  // every page; the end of a scan reloads it at once (api/events.svelte.ts), and a play of this
  // browser marks "Più ascoltati" stale (playsChanged).
  const albums = createInfiniteQuery(() => {
    const { sort, genre } = query;
    return {
      queryKey: [...keys.albumList, sort, genre ?? null],
      staleTime: 5 * 60_000,
      queryFn: async ({ pageParam }: { pageParam: string | undefined }) =>
        (
          await api.GET('/api/albums', {
            params: { query: { sort, genre, cursor: pageParam, limit: 500 } }
          })
        ).data!,
      initialPageParam: undefined as string | undefined,
      getNextPageParam: (last: { next?: string | null }) => last.next ?? undefined
    };
  });
  $effect(() => {
    if (albums.hasNextPage && !albums.isFetchingNextPage && !albums.isError) {
      void albums.fetchNextPage();
    }
  });
  const items = $derived(albums.data?.pages.flatMap((p) => p.items) ?? []);

  const summary = createQuery(() => ({
    queryKey: [...keys.library, 'summary'],
    queryFn: async () => (await api.GET('/api/library/summary')).data!
  }));
  const genres = createQuery(() => ({
    queryKey: [...keys.genres, 'list'],
    queryFn: async () => (await api.GET('/api/genres')).data!
  }));

  // The summary in a line, in the compact bar.
  const facts = $derived.by(() => {
    if (!summary.data) return '';
    const { albums, tracks, duration_ms, artists } = summary.data;
    return [
      m.albums_count({ count: albums }),
      m.tracks_count({ count: tracks }),
      // One also for less than an hour: "< 1 ora".
      m.hours_count({
        count: Math.max(1, Math.round(duration_ms / 3_600_000)),
        hours: formatHours(duration_ms)
      }),
      m.artists_count({ count: artists })
    ].join(' · ');
  });
  const genre = $derived(genres.data?.find((g) => g.id === query.genre));

  const sortLabels = $derived({
    added: m.albums_sort_added(),
    title: m.albums_sort_title(),
    artist: m.albums_sort_artist(),
    year: m.albums_sort_year(),
    plays: m.albums_sort_plays()
  });
  const filters = $derived([
    { key: 'all', label: m.albums_genre_all(), count: summary.data?.albums },
    ...(genres.data ?? [])
      .filter((g) => g.album_count > 0)
      .map((g) => ({ key: String(g.id), label: g.name, count: g.album_count }))
  ]);

  const current = $derived(currentAlbum());

  // The letter index follows the title, or the artist when sorted by artist. In another sort a
  // letter sorts by title first, then jumps there once its page has come.
  const alphabetical = $derived(query.sort === 'title' || query.sort === 'artist');
  const names = $derived(items.map((a) => indexName(query.sort, a)));
  const first = $derived(firstIndexByLetter(names));
  let active = $state(0);
  let pending: string | undefined = $state();
  let grid: { focusItem(index: number): Promise<void> } | undefined = $state();
  let table: { focusRow(index: number): Promise<void> | undefined } | undefined = $state();

  const jump = (index: number) => void (grid?.focusItem(index) ?? table?.focusRow(index));

  function pick(index: number, letter: string) {
    if (alphabetical) return jump(index);
    pending = letter;
    set({ sort: 'title' });
  }

  $effect(() => {
    if (!pending || query.sort !== 'title') return;
    const index = first.get(pending);
    if (index !== undefined) {
      pending = undefined;
      jump(index);
    } else if (!albums.hasNextPage && !albums.isFetching) pending = undefined;
  });
</script>

<ListPage
  title={m.nav_albums()}
  {facts}
  filter={genre && {
    label: m.list_genre(),
    name: genre.name,
    count: genre.album_count,
    clear: m.list_genre_clear({ genre: genre.name })
  }}
  onclear={() => set({ genre: undefined })}
>
  {#snippet controls()}
    <ListToolbar
      sorts={SORTS.map((value) => ({ value, label: sortLabels[value] }))}
      sort={query.sort}
      {view}
      {size}
      onsort={(sort) => set({ sort })}
      onview={(view) => {
        set({ view });
        void savePrefs({ album_view: view });
      }}
      onsize={(cover_size) => void savePrefs({ cover_size })}
    />
  {/snippet}
  {#snippet intro()}
    <div class="overview">
      {#if summary.data}
        <ListSummary
          label={m.albums_summary()}
          facts={[
            [m.albums_summary_albums(), formatNumber(summary.data.albums)],
            [m.albums_summary_tracks(), formatNumber(summary.data.tracks)],
            [m.albums_summary_hours(), formatHours(summary.data.duration_ms)],
            [m.albums_summary_artists(), formatNumber(summary.data.artists)]
          ]}
        />
      {/if}
      <ListFilters
        label={m.albums_genres()}
        items={filters}
        selected={String(query.genre ?? 'all')}
        onpick={(key) => set({ genre: key === 'all' ? undefined : Number(key) })}
      />
    </div>
  {/snippet}
  <PageState
    loading={albums.isPending}
    error={albums.isError}
    empty={items.length === 0}
    onretry={() => void albums.refetch()}
    emptyTitle={m.albums_empty_title()}
    emptyDescription={m.albums_empty_description()}
  >
    <div class="body">
      <div class="box">
        <AlbumMenu albums={items} me={me.data} {features}>
          {#if view === 'grid'}
            <VirtualGrid
              bind:this={grid}
              bind:active
              {items}
              label={m.nav_albums()}
              columns={(width, gap) => coverColumns(width, size, gap)}
            >
              {#snippet item(album, tabindex)}
                <AlbumCard
                  {album}
                  me={me.data}
                  {features}
                  now={nowOf(album.id, current)}
                  {tabindex}
                />
              {/snippet}
            </VirtualGrid>
          {:else}
            <AlbumTable
              bind:this={table}
              bind:active
              albums={items}
              me={me.data}
              {features}
              {current}
            />
          {/if}
        </AlbumMenu>
      </div>
      <AlphabetIndex
        {first}
        current={alphabetical && names[active] !== undefined ? letterOf(names[active]) : undefined}
        label={m.albums_index()}
        emptyLabel={m.albums_index_empty()}
        onpick={pick}
      />
    </div>
  </PageState>
</ListPage>

<style>
  .overview {
    display: flex;
    flex-direction: column;
    gap: var(--space-5);
  }

  .body {
    display: flex;
    gap: var(--space-6);
    align-items: flex-start;
  }

  .box {
    flex: 1;
    min-width: 0;
  }

  @media (max-width: 800px) {
    .body {
      gap: var(--space-2);
    }
  }
</style>
