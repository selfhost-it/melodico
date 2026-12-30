<script lang="ts">
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { page } from '$app/state';
  import { createInfiniteQuery, createQuery } from '@tanstack/svelte-query';
  import { can } from '../../../lib/actions/actions';
  import { shown } from '../../../lib/actions/userdata.svelte';
  import { albumLetters, favoritesFirst } from '../../../lib/albums/order';
  import SortMenu from '../../../lib/albums/SortMenu.svelte';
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
  import GenreSelect from '../../../lib/albums/GenreSelect.svelte';
  import ListToolbar from '../../../lib/shell/ListToolbar.svelte';
  import PageState from '../../../lib/shell/PageState.svelte';
  import { meQuery, prefsQuery, savePrefs, serverQuery } from '../../../lib/shell/session';
  import AlphabetIndex from '../../../lib/virtual/AlphabetIndex.svelte';
  import { letterOf } from '../../../lib/virtual/letters';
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

  const contribute = $derived(can(me.data).contribute);
  const grouped = $derived(contribute && !!prefs.data?.album_favorites_first);

  let list = $state<ListPage>();

  function set(change: Partial<AlbumsState>, replace = false) {
    pending = undefined;
    if ('sort' in change || 'genre' in change) list?.showFirst();
    const search = writeState({ ...query, ...change });
    // eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved, with its query
    void goto(resolve('/(app)/albums') + search, { reset: false, replace });
  }

  // Every page of the list, one after the other: the letter index needs them all (8,000 albums
  // are 16 pages of 500). Fresh for 5 minutes, so a focus or a quick return to the page does not reload
  // every page; the end of a scan reloads it at once (api/events.svelte.ts), and a play of this
  // browser marks "Più ascoltati" stale (playsChanged).
  const albums = createInfiniteQuery(() => {
    const { sort, genre } = query;
    const favorites_first = grouped || undefined;
    return {
      queryKey: [...keys.albumList, sort, genre ?? null, grouped],
      enabled: !prefs.isPending && !me.isPending,
      staleTime: 5 * 60_000,
      queryFn: async ({ pageParam }: { pageParam: string | undefined }) =>
        (
          await api.GET('/api/albums', {
            params: { query: { sort, genre, favorites_first, cursor: pageParam, limit: 500 } }
          })
        ).data!,
      initialPageParam: undefined as string | undefined,
      getNextPageParam: (last: { next?: string | null }) => last.next ?? undefined
    };
  });
  $effect(() => {
    if (albums.hasNextPage && !albums.isFetching && !albums.isError) {
      void albums.fetchNextPage();
    }
  });
  const loaded = $derived(albums.data?.pages.flatMap((p) => p.items) ?? []);
  const items = $derived(
    grouped
      ? favoritesFirst(loaded, query.sort, (album) =>
          shown('album', album.id, 'favorite', album.favorite)
        )
      : loaded
  );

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
  const choices = $derived(genres.data?.filter((g) => g.album_count > 0) ?? []);
  const genre = $derived(choices.find((g) => g.id === query.genre));

  // A deleted genre in an old link should not leave an empty list with no way to clear it.
  $effect(() => {
    if (page.url.searchParams.has('genre') && genres.isSuccess && !genres.isFetching && !genre) {
      set({ genre: undefined }, true);
    }
  });

  const sortLabels = $derived({
    added: m.albums_sort_added(),
    title: m.albums_sort_title(),
    artist: m.albums_sort_artist(),
    year: m.albums_sort_year(),
    plays: m.albums_sort_plays()
  });
  const sorts = $derived(SORTS.map((value) => ({ value, label: sortLabels[value] })));
  const current = $derived(currentAlbum());

  // The letter index follows the title, or the artist when sorted by artist. In another sort a
  // letter sorts by title first, then jumps there once its page has come.
  const alphabetical = $derived(query.sort === 'title' || query.sort === 'artist');
  const names = $derived(items.map((a) => indexName(query.sort, a)));
  const first = $derived(albumLetters(names, items, grouped));
  let active = $state(0);
  let pending: string | undefined = $state();
  let grid: { focusItem(index: number): Promise<void> } | undefined = $state();
  let table: { focusRow(index: number): Promise<void> | undefined } | undefined = $state();

  const jump = (index: number) => void (grid?.focusItem(index) ?? table?.focusRow(index));

  function pick(index: number, letter: string) {
    pending = undefined;
    if (alphabetical && (!grouped || !items[index].favorite || !albums.hasNextPage))
      return jump(index);
    if (!alphabetical) set({ sort: 'title' });
    pending = letter;
  }

  $effect(() => {
    if (!pending || !alphabetical) return;
    const index = first.get(pending);
    if (index !== undefined) {
      if (grouped && items[index].favorite && albums.hasNextPage) return;
      pending = undefined;
      jump(index);
    } else if (!albums.hasNextPage && !albums.isFetching) pending = undefined;
  });
</script>

<ListPage title={m.nav_albums()} {facts} bind:this={list}>
  {#snippet leadControl()}
    <GenreSelect
      genres={choices}
      {genre}
      total={summary.data?.albums}
      onpick={(genre) => set({ genre })}
    />
  {/snippet}
  {#snippet controls()}
    <ListToolbar
      {sorts}
      sort={query.sort}
      {view}
      {size}
      onsort={(sort) => set({ sort })}
      onview={(view) => {
        set({ view });
        void savePrefs({ album_view: view });
      }}
      onsize={(cover_size) => void savePrefs({ cover_size })}
    >
      {#snippet sortControl(options, sort, onsort)}
        <SortMenu
          sorts={options}
          {sort}
          {contribute}
          first={grouped}
          {onsort}
          ontoggle={() => {
            pending = undefined;
            list?.showFirst();
            void savePrefs({ album_favorites_first: !grouped });
          }}
        />
      {/snippet}
    </ListToolbar>
  {/snippet}
  {#snippet intro()}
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
                  {grouped}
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
              {grouped}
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
