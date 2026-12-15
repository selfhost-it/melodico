<script lang="ts">
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { page } from '$app/state';
  import { createInfiniteQuery, createQuery } from '@tanstack/svelte-query';
  import AlbumCard from '../../../lib/albums/AlbumCard.svelte';
  import AlbumMenu from '../../../lib/albums/AlbumMenu.svelte';
  import AlbumTable from '../../../lib/albums/AlbumTable.svelte';
  import Genres from '../../../lib/albums/Genres.svelte';
  import { currentAlbum, nowOf } from '../../../lib/albums/now';
  import { indexName, readState, writeState, type AlbumsState } from '../../../lib/albums/state';
  import Summary from '../../../lib/albums/Summary.svelte';
  import Toolbar from '../../../lib/albums/Toolbar.svelte';
  import { api, keys } from '../../../lib/api';
  import { coverColumns } from '../../../lib/components/cover';
  import { m } from '../../../lib/paraglide/messages';
  import Page from '../../../lib/shell/Page.svelte';
  import PageState from '../../../lib/shell/PageState.svelte';
  import { meQuery, prefsQuery, savePrefs } from '../../../lib/shell/session';
  import AlphabetIndex from '../../../lib/virtual/AlphabetIndex.svelte';
  import { firstIndexByLetter, letterOf } from '../../../lib/virtual/letters';
  import VirtualGrid from '../../../lib/virtual/VirtualGrid.svelte';

  // The Albums page: sort, genre and view in the address, the view and the
  // size of the covers in the preferences.
  const me = meQuery();
  const prefs = prefsQuery();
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

<div class="head">
  <Page title={m.nav_albums()} />
  <Toolbar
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
</div>
<div class="page">
  {#if summary.data}<Summary summary={summary.data} />{/if}
  <Genres
    genres={genres.data ?? []}
    total={summary.data?.albums}
    selected={query.genre}
    onpick={(genre) => set({ genre })}
  />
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
        <AlbumMenu albums={items} me={me.data}>
          {#if view === 'grid'}
            <VirtualGrid
              bind:this={grid}
              bind:active
              {items}
              label={m.nav_albums()}
              columns={(width, gap) => coverColumns(width, size, gap)}
            >
              {#snippet item(album, tabindex)}
                <AlbumCard {album} me={me.data} now={nowOf(album.id, current)} {tabindex} />
              {/snippet}
            </VirtualGrid>
          {:else}
            <AlbumTable bind:this={table} bind:active albums={items} me={me.data} {current} />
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
</div>

<style>
  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    justify-content: space-between;
    gap: var(--space-4);
    margin-bottom: var(--space-5);
  }

  .head :global(h1) {
    margin: 0;
  }

  .page {
    display: flex;
    flex-direction: column;
    gap: var(--space-5);
  }

  .body {
    display: flex;
    gap: var(--space-6);
    align-items: flex-start;
  }

  /* The list scrolls in its own box, the height of the window below the bar. */
  .box {
    flex: 1;
    min-width: 0;
    height: calc(100dvh - 120px);
    min-height: 420px;
  }

  /* The letter index stays on a narrow screen, as tall as the list (AlphabetIndex). */
  @media (max-width: 800px) {
    .body {
      align-items: stretch;
      gap: var(--space-2);
    }
  }
</style>
