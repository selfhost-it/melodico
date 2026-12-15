<script lang="ts">
  import { afterNavigate } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { page } from '$app/state';
  import { createQuery } from '@tanstack/svelte-query';
  import { tick } from 'svelte';
  import { play } from '../../../../lib/actions/actions';
  import { formatOf } from '../../../../lib/album/album';
  import { ApiError, api, keys } from '../../../../lib/api';
  import ArtistHero from '../../../../lib/artists/ArtistHero.svelte';
  import Collaborations from '../../../../lib/artists/Collaborations.svelte';
  import SameGenre from '../../../../lib/artists/SameGenre.svelte';
  import TopTracks from '../../../../lib/artists/TopTracks.svelte';
  import Card from '../../../../lib/components/Card.svelte';
  import EmptyState from '../../../../lib/components/EmptyState.svelte';
  import { formatNumber, formatRelative } from '../../../../lib/i18n/format';
  import { artistName } from '../../../../lib/i18n/names';
  import { m } from '../../../../lib/paraglide/messages';
  import Page from '../../../../lib/shell/Page.svelte';
  import PageState from '../../../../lib/shell/PageState.svelte';
  import { meQuery } from '../../../../lib/shell/session';

  // The page of an artist, also of an artist who is only a guest.
  const id = $derived(Number(page.params.id));
  const me = meQuery();
  const artist = createQuery(() => ({
    queryKey: [...keys.artists, id],
    queryFn: async () => (await api.GET('/api/artists/{id}', { params: { path: { id } } })).data!
  }));
  const data = $derived(artist.data);
  // The heading comes with the artist, after the layout looked for it: focus it then, as after
  // every navigation (routes/+layout.svelte), unless the user moved meanwhile.
  let focusHeading = false;
  afterNavigate(({ type }) => (focusHeading = type !== 'enter'));
  $effect(() => {
    if (!data || !focusHeading) return;
    focusHeading = false;
    void tick().then(() => {
      if (document.activeElement === document.body)
        document.querySelector<HTMLElement>('h1.page-title')?.focus();
    });
  });
  const missing = $derived(artist.error instanceof ApiError && artist.error.status === 404);
  const ago = (seconds: number | null | undefined) =>
    seconds ? formatRelative(new Date(seconds * 1000)) : m.artists_never();
  const stats = $derived(
    data && [
      { label: m.artist_total_plays(), value: formatNumber(data.artist.plays) },
      { label: m.artist_last_played(), value: ago(data.artist.last_played_at) },
      { label: m.artist_top_track(), value: data.top_tracks[0]?.title ?? '—' },
      { label: m.artist_since(), value: ago(data.artist.added_at) }
    ]
  );
  const albumMeta = (a: { year?: number | null; track_count: number; format?: string | null }) =>
    [a.year, m.tracks_count({ count: a.track_count }), a.format && formatOf(a.format)]
      .filter(Boolean)
      .join(' · ');
</script>

<svelte:head>
  {#if !missing}<title
      >{m.page_title({ page: artistName(data?.artist.name) ?? m.page_artist() })}</title
    >{/if}
</svelte:head>

{#if missing}
  <Page title={m.page_artist()}>
    <EmptyState
      icon="artist"
      title={m.artist_not_found_title()}
      description={m.artist_not_found_description()}
    />
  </Page>
{:else}
  <PageState loading={artist.isPending} error={artist.isError} onretry={() => artist.refetch()}>
    {#if data && stats}
      <div class="artist">
        <ArtistHero page={data} me={me.data} />
        <section aria-label={m.artist_stats()}>
          <dl>
            {#each stats as stat (stat.label)}
              <div>
                <dt>{stat.label}</dt>
                <dd>{stat.value}</dd>
              </div>
            {/each}
          </dl>
        </section>
        <TopTracks tracks={data.top_tracks} me={me.data} />
        <section aria-labelledby="albums-title">
          <h2 id="albums-title">{m.artist_albums()}</h2>
          {#if data.albums.length}
            <ul class="albums">
              {#each data.albums as album (album.id)}
                <li>
                  <Card
                    title={album.title}
                    subtitle={albumMeta(album)}
                    href={resolve('/(app)/albums/[id]', { id: String(album.id) })}
                    src={album.cover_hash
                      ? `/api/images/album/${album.id}?size=256&v=${album.cover_hash}`
                      : undefined}
                    playLabel={m.action_play({ title: album.title })}
                    onplay={() =>
                      void play({
                        kind: 'album',
                        id: album.id,
                        title: album.title,
                        artist_id: data.artist.id
                      })}
                  />
                </li>
              {/each}
            </ul>
          {:else}
            <p class="empty">{m.artist_albums_empty()}</p>
          {/if}
        </section>
        {#if data.collaborations.length}
          <Collaborations tracks={data.collaborations} artist={data.artist.id} me={me.data} />
        {/if}
        <SameGenre artists={data.similar} count={data.similar_count} genre={data.artist.genre} />
      </div>
    {/if}
  </PageState>
{/if}

<style>
  .artist :global(section) {
    margin-bottom: var(--space-10);
  }

  .artist :global(section h2) {
    margin: 0 0 var(--space-4);
    font-size: var(--font-size-h3);
  }

  dl {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
    gap: var(--space-4);
    margin: 0;
  }

  dl div {
    min-width: 0;
    padding: var(--space-4) var(--space-5);
    border: 1px solid var(--white-06);
    border-radius: var(--radius-2xl);
    background: var(--white-04);
  }

  dt {
    color: var(--text-muted);
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: var(--tracking-label);
    text-transform: uppercase;
  }

  dd {
    margin: var(--space-1) 0 0;
    overflow: hidden;
    font-size: var(--font-size-xl);
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .albums {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(188px, 1fr));
    gap: var(--space-8) var(--space-6);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .empty {
    margin: 0;
    color: var(--text-muted);
  }
</style>
