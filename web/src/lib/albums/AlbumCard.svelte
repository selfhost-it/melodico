<script lang="ts">
  import { resolve } from '$app/paths';
  import { can, menu } from '../actions/actions';
  import AlbumHeart from './AlbumHeart.svelte';
  import type { components } from '../api/schema';
  import Icon from '../components/Icon.svelte';
  import Card from '../components/Card.svelte';
  import DropdownMenu from '../components/DropdownMenu.svelte';
  import { artistName } from '../i18n/names';
  import { m } from '../paraglide/messages';
  import type { Features, Me } from '../shell/session';
  import NowBadge from './NowBadge.svelte';
  import { toggle, type Now } from './now';

  type Album = components['schemas']['AlbumCard'];

  /**
   * An album of the grid of the Albums page: on hover and focus "Riproduci …", the favorite and "Altre
   * azioni"; the album that plays shows "In ascolto". The right click opens the same menu
   * (AlbumMenu). The favorite and the menu come with the first hover or focus: rendered on every
   * card they would slow the scroll through 8,000 albums. `features`, of the server info, adds
   * "Cerca metadati" to the menu.
   */
  let {
    album,
    me,
    features,
    grouped,
    now,
    tabindex
  }: {
    album: Album;
    grouped: boolean;
    me?: Me;
    features?: Features | null;
    now: Now;
    tabindex: number;
  } = $props();

  const target = $derived({
    kind: 'album' as const,
    id: album.id,
    title: album.title,
    artist_id: album.artist_id,
    cover_hash: album.cover_hash
  });
  const actions = $derived(menu(target, me, features));
  let armed = $state(false);
  // The artist links to its page when the album has a main artist; a name alone stays text.
  const artist = $derived(
    album.artist_id != null && album.artist
      ? {
          name: artistName(album.artist),
          href: resolve('/(app)/artists/[id]', { id: String(album.artist_id) })
        }
      : undefined
  );
  const subtitle = $derived(
    [artist ? null : artistName(album.artist), album.year].filter((x) => x != null).join(' · ')
  );
</script>

<!-- Hover and focus only render the tools: no interaction of its own. -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="album"
  data-album={album.id}
  onpointerenter={() => (armed = true)}
  onfocusin={() => (armed = true)}
>
  <Card
    title={album.title}
    {subtitle}
    {artist}
    href={resolve('/(app)/albums/[id]', { id: String(album.id) })}
    src={album.cover_hash
      ? `/api/images/album/${album.id}?size=512&v=${album.cover_hash}`
      : undefined}
    playLabel={now === 'playing'
      ? m.action_pause({ title: album.title })
      : m.action_play({ title: album.title })}
    playing={now === 'playing'}
    current={now !== undefined}
    onplay={() => toggle(target, now)}
    {tabindex}
  >
    {#snippet overlay()}
      {#if now}<span class="badge"><NowBadge playing={now === 'playing'} /></span>{/if}
      {#if grouped && album.favorite}
        <span class="badge favorite" role="img" aria-label={m.albums_favorite()}>
          <Icon name="heart" size={15} filled />
        </span>
      {/if}
      {#if armed}
        <div class="tools">
          {#if can(me).contribute}<AlbumHeart {album} {grouped} {tabindex} />{/if}
          <DropdownMenu label={m.action_more({ title: album.title })} {...actions} {tabindex} />
        </div>
      {/if}
    {/snippet}
  </Card>
</div>

<style>
  .badge {
    position: absolute;
    top: 10px;
    left: 10px;
    transition: opacity 0.2s ease;
  }

  /* The tools take the top of the cover; the pause button still marks the album that plays. */
  :global(.card:hover) .badge,
  :global(.card:focus-within) .badge {
    opacity: 0;
  }

  .favorite {
    display: grid;
    place-items: center;
    left: auto;
    right: 10px;
    width: 28px;
    height: 28px;
    border-radius: 50%;
    background: rgba(11, 11, 15, 0.8);
    color: var(--accent);
    pointer-events: none;
  }

  .tools {
    position: absolute;
    top: 8px;
    right: 8px;
    display: flex;
    gap: 2px;
    border-radius: var(--radius-full);
    background: rgba(11, 11, 15, 0.8);
    opacity: 0;
    transition: opacity 0.2s ease;
  }

  :global(.card:hover) .tools,
  :global(.card:focus-within) .tools,
  .tools:has(:global([aria-expanded='true'])) {
    opacity: 1;
  }
</style>
