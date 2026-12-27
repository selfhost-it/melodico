<script lang="ts">
  import { page } from '$app/state';
  import { createQuery } from '@tanstack/svelte-query';
  import { menu, play, type Target } from '../../../lib/actions/actions';
  import Favorite from '../../../lib/actions/Favorite.svelte';
  import Rating from '../../../lib/actions/Rating.svelte';
  import { api, keys } from '../../../lib/api';
  import ContextMenu from '../../../lib/components/ContextMenu.svelte';
  import DropdownMenu from '../../../lib/components/DropdownMenu.svelte';
  import { submenu } from '../../../lib/components/menu';
  import PlaylistChoices from '../../../lib/playlists/PlaylistChoices.svelte';
  import Toaster from '../../../lib/components/Toaster.svelte';
  import { m } from '../../../lib/paraglide/messages';
  import { appPlayer } from '../../../lib/player/app';
  import AddSelection from '../../../lib/playlists/AddSelection.svelte';
  import { meQuery } from '../../../lib/shell/session';

  // The track of ?track=ID, its album and its artist, each with the shared actions, against
  // a real server: for development and the Playwright tests (web/tests/actions.spec.ts).
  const id = Number(page.url.searchParams.get('track'));
  const me = meQuery();
  const player = appPlayer();

  const tracks = createQuery(() => ({
    queryKey: [...keys.tracks, 'dev-actions'],
    queryFn: async () => (await api.GET('/api/tracks', { params: { query: { limit: 500 } } })).data
  }));
  const track = $derived(tracks.data?.items.find((t) => t.id === id));
  const albumId = $derived(track?.album_id ?? 0);
  const artistId = $derived(track?.artists[0]?.id ?? 0);
  const album = createQuery(() => ({
    queryKey: [...keys.albums, albumId],
    queryFn: async () =>
      (await api.GET('/api/albums/{id}', { params: { path: { id: albumId } } })).data,
    enabled: albumId > 0
  }));
  const artist = createQuery(() => ({
    queryKey: [...keys.artists, artistId],
    queryFn: async () =>
      (await api.GET('/api/artists/{id}', { params: { path: { id: artistId } } })).data,
    enabled: artistId > 0
  }));

  type Row = { target: Target; title: string; rating?: number | null; favorite: boolean };
  const rows: Row[] = $derived.by(() => {
    const list: Row[] = [];
    if (track) {
      const { title, rating, favorite } = track;
      list.push({ target: { kind: 'track', track }, title, rating, favorite });
    }
    const a = album.data;
    if (a) {
      const target: Target = { kind: 'album', id: a.id, title: a.title, artist_id: a.artist_id };
      list.push({ target, title: a.title, rating: a.rating, favorite: a.favorite });
    }
    const r = artist.data;
    if (r) {
      const target: Target = { kind: 'artist', id: r.artist.id, name: r.artist.name };
      list.push({ target, title: r.artist.name, rating: r.rating, favorite: r.favorite });
    }
    return list;
  });
  // The tracks of the album of the track, as if selected in the Tracks list.
  const selection = $derived((tracks.data?.items ?? []).filter((t) => t.album_id === albumId));
  const idOf = (t: Target) => (t.kind === 'track' ? t.track.id : t.id);
</script>

<main lang="en">
  <h1>Actions</h1>
  {#each rows as row (row.target.kind)}
    <section aria-label={row.target.kind}>
      <ContextMenu {...menu(row.target, me.data)}>
        <div class="row">
          <button type="button" class="btn btn-secondary" onclick={() => void play(row.target)}>
            {m.action_play({ title: row.title })}
          </button>
          <span>{row.title}</span>
          <Rating
            kind={row.target.kind}
            id={idOf(row.target)}
            title={row.title}
            rating={row.rating}
          />
          <Favorite
            kind={row.target.kind}
            id={idOf(row.target)}
            title={row.title}
            favorite={row.favorite}
          />
          <DropdownMenu
            label={m.action_more({ title: row.title })}
            {...menu(row.target, me.data)}
          />
          {#if row.target.kind === 'artist' && me.data && me.data.role !== 'listener'}
            <!-- Exercise this target separately from the artist's queue-only menu. -->
            <DropdownMenu
              label="Artist playlists"
              items={[
                {
                  label: m.action_add_to_playlist(),
                  submenu: submenu(PlaylistChoices, { target: row.target })
                }
              ]}
            />
          {/if}
        </div>
      </ContextMenu>
    </section>
  {/each}
  <section aria-label="selection">
    <AddSelection tracks={selection} />
  </section>
  <dl>
    <dt>Queue</dt>
    <dd data-testid="queue">{player.queue.tracks.map((t) => t.id).join(',')}</dd>
  </dl>
</main>
<Toaster dismissLabel={m.close()} />

<style>
  main {
    padding: 40px;
  }

  .row {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-2) 0;
  }
</style>
