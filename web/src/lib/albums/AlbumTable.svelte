<script lang="ts">
  import { resolve } from '$app/paths';
  import { can, menu } from '../actions/actions';
  import AlbumHeart from './AlbumHeart.svelte';
  import type { components } from '../api/schema';
  import Cover from '../components/Cover.svelte';
  import DropdownMenu from '../components/DropdownMenu.svelte';
  import Icon from '../components/Icon.svelte';
  import { formatDuration } from '../i18n/format';
  import { artistName } from '../i18n/names';
  import { m } from '../paraglide/messages';
  import type { Features, Me } from '../shell/session';
  import { SvelteSet } from 'svelte/reactivity';
  import VirtualTable from '../virtual/VirtualTable.svelte';
  import NowBadge from './NowBadge.svelte';
  import { nowOf, toggle } from './now';

  type Album = components['schemas']['AlbumCard'];

  /**
   * "Vista a elenco": the albums as rows, with the same actions as the cards of the grid. As on the
   * cards, the favorite and the menu of a row come with its first hover or focus.
   */
  let {
    albums,
    me,
    features,
    grouped,
    current,
    active = $bindable(0)
  }: {
    albums: readonly Album[];
    me?: Me;
    features?: Features | null;
    grouped: boolean;
    current?: number;
    active?: number;
  } = $props();

  let table: { focusRow(index: number): Promise<void> } | undefined = $state();

  /** Scrolls to an album and moves the focus there. */
  export function focusRow(index: number) {
    return table?.focusRow(index);
  }

  const columns = $derived([
    { label: m.albums_column_album(), width: 'minmax(0, 3fr)', min: 140 },
    { label: m.albums_sort_artist(), width: 'minmax(0, 2fr)', min: 100, rank: 1 },
    { label: m.albums_sort_year(), width: '64px', numeric: true, rank: 4 },
    { label: m.albums_summary_tracks(), width: '64px', numeric: true, rank: 3 },
    { label: m.albums_column_duration(), width: '96px', numeric: true, rank: 2 },
    { label: m.albums_column_actions(), width: '136px' }
  ]);
  const armed = new SvelteSet<number>();
  function arm(event: Event) {
    const element = (event.target as Element).closest<HTMLElement>('[data-album]');
    if (element) armed.add(Number(element.dataset.album));
  }
  const targetOf = (a: Album) =>
    ({
      kind: 'album',
      id: a.id,
      title: a.title,
      artist_id: a.artist_id,
      cover_hash: a.cover_hash
    }) as const;
</script>

<!-- Hover and focus only render the tools of a row: no interaction of its own. -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="rows" onpointerover={arm} onfocusin={arm}>
  <VirtualTable bind:this={table} bind:active rows={albums} {columns} label={m.nav_albums()}>
    {#snippet cell(album, column, tabindex)}
      {@const now = nowOf(album.id, current)}
      {#if column === 0}
        <span class="title" data-album={album.id}>
          <!-- The thumbnail repeats the title link for the pointer: out of the tab order. -->
          <a
            href={resolve('/(app)/albums/[id]', { id: String(album.id) })}
            class="cover"
            tabindex="-1"
            aria-hidden="true"
          >
            <Cover
              seed={album.title}
              src={album.cover_hash
                ? `/api/images/album/${album.id}?size=64&v=${album.cover_hash}`
                : undefined}
            />
          </a>
          <a href={resolve('/(app)/albums/[id]', { id: String(album.id) })} {tabindex}>
            {album.title}
          </a>
          {#if now}<NowBadge playing={now === 'playing'} />{/if}
        </span>
      {:else if column === 1}
        {#if album.artist_id != null && album.artist}
          <a href={resolve('/(app)/artists/[id]', { id: String(album.artist_id) })} {tabindex}>
            {artistName(album.artist)}
          </a>
        {:else}
          {artistName(album.artist) ?? ''}
        {/if}
      {:else if column === 2}
        {album.year ?? ''}
      {:else if column === 3}
        {album.track_count}
      {:else if column === 4}
        {formatDuration(album.duration_ms / 1000)}
      {:else}
        <span class="actions" data-album={album.id}>
          <button
            type="button"
            class="btn btn-icon"
            aria-label={now === 'playing'
              ? m.action_pause({ title: album.title })
              : m.action_play({ title: album.title })}
            onclick={() => toggle(targetOf(album), now)}
            {tabindex}
          >
            <Icon name={now === 'playing' ? 'pause' : 'play'} size={18} />
          </button>
          {#if can(me).contribute && (armed.has(album.id) || (grouped && album.favorite))}
            <AlbumHeart {album} {grouped} {tabindex} />
          {/if}
          {#if armed.has(album.id)}
            <DropdownMenu
              label={m.action_more({ title: album.title })}
              {...menu(targetOf(album), me, features)}
              {tabindex}
            />
          {/if}
        </span>
      {/if}
    {/snippet}
  </VirtualTable>
</div>

<style>
  .rows {
    height: 100%;
  }

  .title {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    min-width: 0;
  }

  .title a:not(.cover) {
    overflow: hidden;
    font-weight: 600;
    text-overflow: ellipsis;
  }

  .cover {
    flex: none;
    width: 40px;
    -webkit-touch-callout: none;
  }

  .cover :global(.cover) {
    border-radius: var(--radius-sm);
  }

  .actions {
    display: flex;
    align-items: center;
    gap: 2px;
  }
</style>
