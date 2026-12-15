<script lang="ts">
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { page } from '$app/state';
  import { createQuery } from '@tanstack/svelte-query';
  import { api, keys } from '../../../lib/api';
  import ArtistCard from '../../../lib/artists/ArtistCard.svelte';
  import ArtistList from '../../../lib/artists/ArtistList.svelte';
  import { allArtists, artistMeta } from '../../../lib/artists/list';
  import { readState, writeState, type ArtistsState } from '../../../lib/artists/state';
  import Chip from '../../../lib/components/Chip.svelte';
  import Icon from '../../../lib/components/Icon.svelte';
  import { searchable } from '../../../lib/deezer/deezer';
  import { formatNumber } from '../../../lib/i18n/format';
  import { m } from '../../../lib/paraglide/messages';
  import Page from '../../../lib/shell/Page.svelte';
  import PageState from '../../../lib/shell/PageState.svelte';
  import { meQuery, prefsQuery, savePrefs, serverQuery } from '../../../lib/shell/session';

  // The Artists page: the main artists of at least one album; a guest only
  // has a page of its own. Sort, view and genre are in the address, and the view in the preferences
  // too, as on Albums.
  const prefs = prefsQuery();
  const query = $derived(readState(page.url.searchParams));
  const sort = $derived(query.sort);
  const view = $derived(query.view ?? prefs.data?.artist_view ?? 'grid');
  const genre = $derived(query.genre);

  function set(change: Partial<ArtistsState>) {
    const search = writeState({ ...query, ...change });
    // eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved, with its query
    void goto(resolve('/(app)/artists') + search, { reset: false });
  }
  const me = meQuery();
  const server = serverQuery();
  // "Cerca immagine" on the artists without a picture.
  const find = $derived(searchable(me.data, server.data?.features));
  const list = createQuery(() => ({
    queryKey: [...keys.artists, 'all', sort],
    queryFn: () => allArtists(sort)
  }));
  const summary = createQuery(() => ({
    queryKey: [...keys.library, 'summary'],
    queryFn: async () => (await api.GET('/api/library/summary')).data
  }));
  const all = $derived(list.data ?? []);
  // The genre of each artist is the one of its card, so the counts add up to "Tutti".
  const artists = $derived(genre ? all.filter((a) => a.genre === genre) : all);
  const genres = $derived(
    Object.entries(
      all.reduce<Record<string, number>>((counts, a) => {
        if (a.genre) counts[a.genre] = (counts[a.genre] ?? 0) + 1;
        return counts;
      }, {})
    ).sort(([a, x], [b, y]) => y - x || a.localeCompare(b))
  );
  // "I più ascoltati": the three most played, above the list unless it is sorted by plays already.
  const featured = $derived(
    sort === 'plays'
      ? []
      : artists
          .filter((a) => a.plays > 0)
          .sort((a, b) => b.plays - a.plays)
          .slice(0, 3)
  );
  const sorts = $derived([
    { key: 'name', label: m.artists_sort_name(), title: m.artists_all_name() },
    { key: 'plays', label: m.artists_sort_plays(), title: m.artists_all_plays() },
    { key: 'added', label: m.artists_sort_added(), title: m.artists_sort_added() }
  ] as const);
  const views = $derived([
    { key: 'grid', label: m.view_grid() },
    { key: 'list', label: m.view_list() }
  ] as const);
  const stats = $derived([
    { label: m.nav_artists(), value: all.length },
    { label: m.artists_with_image(), value: all.filter((a) => a.image).length },
    { label: m.nav_albums(), value: summary.data?.albums },
    { label: m.nav_tracks(), value: summary.data?.tracks }
  ]);
</script>

<Page title={m.nav_artists()}>
  <div class="tools">
    {#if list.data}
      <dl class="summary">
        {#each stats as stat (stat.label)}
          {#if stat.value !== undefined}
            <div>
              <dt>{stat.label}</dt>
              <dd class="num">{formatNumber(stat.value)}</dd>
            </div>
          {/if}
        {/each}
      </dl>
    {/if}
    <div class="controls">
      <div class="segmented" role="group" aria-label={m.artists_sort_label()}>
        {#each sorts as option (option.key)}
          <button
            type="button"
            aria-pressed={sort === option.key}
            onclick={() => set({ sort: option.key })}
          >
            {option.label}
          </button>
        {/each}
      </div>
      <div class="segmented" role="group" aria-label={m.artists_view_label()}>
        {#each views as option (option.key)}
          <button
            type="button"
            class="icon"
            aria-label={option.label}
            aria-pressed={view === option.key}
            onclick={() => {
              set({ view: option.key });
              void savePrefs({ artist_view: option.key });
            }}
          >
            <Icon name={option.key} size={18} />
          </button>
        {/each}
      </div>
    </div>
  </div>
  {#if genres.length}
    <div class="genres" role="group" aria-label={m.artists_genre_label()}>
      <Chip pressed={genre === null} count={all.length} onclick={() => set({ genre: null })}>
        {m.artists_genre_all()}
      </Chip>
      {#each genres as [name, count] (name)}
        <Chip pressed={genre === name} {count} onclick={() => set({ genre: name })}>{name}</Chip>
      {/each}
    </div>
  {/if}
  <PageState
    loading={list.isPending}
    error={list.isError}
    empty={all.length === 0}
    onretry={() => list.refetch()}
    emptyIcon="artist"
    emptyTitle={m.artists_empty_title()}
    emptyDescription={m.artists_empty_description()}
  >
    {#if featured.length}
      <section aria-labelledby="featured-title">
        <h2 id="featured-title">{m.artists_featured()}</h2>
        <ul class="featured">
          {#each featured as artist, i (artist.id)}
            <li>
              <ArtistCard
                {artist}
                me={me.data}
                {find}
                eyebrow={[m.artists_rank({ rank: i + 1 }), artist.genre]
                  .filter(Boolean)
                  .join(' · ')}
                subtitle="{m.plays_count({ count: artist.plays })} · {artistMeta(artist)}"
              />
            </li>
          {/each}
        </ul>
      </section>
    {/if}
    <section aria-labelledby="all-title">
      <div class="all-head">
        <h2 id="all-title">{sorts.find((s) => s.key === sort)?.title}</h2>
        <span>{m.artists_count({ count: artists.length })}</span>
      </div>
      <ArtistList {artists} {view} byName={sort === 'name'} me={me.data} {find} />
    </section>
  </PageState>
</Page>

<style>
  .tools {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-4) var(--space-8);
    align-items: center;
    justify-content: space-between;
    margin: calc(-1 * var(--space-3)) 0 var(--space-8);
  }

  .summary {
    display: flex;
    gap: var(--space-8);
    margin: 0;
  }

  dt {
    color: var(--text-muted);
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: var(--tracking-label);
    text-transform: uppercase;
  }

  dd {
    margin: 2px 0 0;
    font-size: var(--font-size-xl);
    font-weight: 600;
  }

  .genres {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    margin: calc(-1 * var(--space-4)) 0 var(--space-8);
  }

  .controls {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-3);
  }

  .segmented {
    display: flex;
    gap: 2px;
    padding: 4px;
    border: 1px solid var(--white-08);
    border-radius: var(--radius-full);
  }

  .segmented button {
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

  .segmented .icon {
    display: grid;
    place-items: center;
    width: 36px;
    padding: 0;
  }

  .segmented button[aria-pressed='true'] {
    background: var(--text);
    color: var(--bg);
  }

  section {
    margin-bottom: var(--space-10);
  }

  h2 {
    margin: 0 0 var(--space-4);
    font-size: var(--font-size-h4);
  }

  .featured {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(188px, 1fr));
    gap: var(--space-6);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .all-head {
    display: flex;
    gap: var(--space-3);
    align-items: baseline;
  }

  .all-head span {
    color: var(--text-muted);
  }
</style>
