<script lang="ts">
  import { resolve } from '$app/paths';
  import { tint } from '../components/cover';
  import { m } from '../paraglide/messages';
  import { appPlayer } from '../player/app';
  import { tracksOf } from '../player/sources';
  import { playlistCoverUrl } from '../playlists/cover';
  import { playlistMeta } from '../playlists/meta';
  import type { PlaylistSummary } from '../playlists/queries';
  import { mixText, playlistShelf, type Mix } from './home';
  import { playMix } from './queries';
  import BigCard from './BigCard.svelte';
  import CardB from './CardB.svelte';
  import Section from './Section.svelte';
  import Showcase from './Showcase.svelte';

  let {
    playlists,
    mixes = [],
    canCreate
  }: { playlists: PlaylistSummary[]; mixes?: Mix[]; canCreate: boolean } = $props();
  const shelf = $derived(playlistShelf({ playlists, mixes, canCreate }));
  const create = $derived({
    title: m.home_new_playlist(),
    details: m.home_new_playlist_hint(),
    href: resolve('/(app)/playlists')
  });

  function card(p: PlaylistSummary, size: 256 | 512) {
    const id = p.id;
    async function play() {
      appPlayer().play(await tracksOf({ kind: 'playlist', id, target: id }));
    }
    return {
      title: p.name,
      details: playlistMeta(p),
      href: resolve('/(app)/playlists/[id]', { id: String(id) }),
      src: playlistCoverUrl(p, size),
      color: tint(p.name),
      onplay: p.track_count ? play : undefined
    };
  }
</script>

<Section
  title={m.home_playlists()}
  href={resolve('/(app)/playlists')}
  more={m.home_see_all_playlists()}
>
  {#if shelf.first || shelf.createLarge || shelf.mixes.length}
    <Showcase large={!!shelf.first || shelf.createLarge}>
      {#if shelf.first}
        <BigCard
          {...card(shelf.first, 512)}
          label={shelf.first.kind === 'smart' ? m.home_playlist_kind_smart() : undefined}
        />
      {:else if shelf.createLarge}
        <BigCard {...create} create />
      {/if}
      {#each shelf.others as playlist (playlist.id)}
        <CardB
          {...card(playlist, 256)}
          kind={playlist.kind === 'smart' ? m.home_playlist_kind_smart() : m.home_playlist_kind()}
        />
      {/each}
      {#each shelf.mixes as mix (mix.kind)}
        {@const title = mixText(mix).title}
        <CardB
          {mix}
          {title}
          kind={m.home_mix_chip()}
          details={m.tracks_count({ count: mix.track_count }) + ' · ' + m.home_mix_daily()}
          color={mix.covers[0]?.ambient_color ?? tint(title)}
          onplay={() => void playMix(mix)}
        />
      {/each}
      {#if shelf.createLast}
        <CardB {...create} icon="plus" kind={m.home_playlist_kind()} />
      {/if}
    </Showcase>
  {:else}
    <p>{m.home_playlists_empty()}</p>
  {/if}
</Section>

<style>
  p {
    margin: 0;
    color: var(--text-muted);
  }
</style>
