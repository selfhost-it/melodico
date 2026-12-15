<script lang="ts">
  import { resolve } from '$app/paths';
  import { play } from '../actions/actions';
  import Icon from '../components/Icon.svelte';
  import { formatNumber, formatRelative } from '../i18n/format';
  import { artistName } from '../i18n/names';
  import { m } from '../paraglide/messages';
  import type { Me } from '../shell/session';
  import AlphabetIndex from '../virtual/AlphabetIndex.svelte';
  import { firstIndexByLetter, letterOf } from '../virtual/letters';
  import VirtualGrid from '../virtual/VirtualGrid.svelte';
  import VirtualTable from '../virtual/VirtualTable.svelte';
  import ArtistCard from './ArtistCard.svelte';
  import ArtistImage from './ArtistImage.svelte';
  import { artistMeta, type Artist } from './list';

  /**
   * Every artist, as a grid of pictures or as a table, with the alphabetical index
   * when they are sorted by name. Only the artists on screen are rendered.
   */
  let {
    artists,
    view,
    byName,
    me,
    find = false
  }: {
    artists: Artist[];
    view: 'grid' | 'list';
    byName: boolean;
    me?: Me;
    find?: boolean;
  } = $props();

  let grid: { focusItem(index: number): Promise<void> } | undefined = $state();
  let table: { focusRow(index: number): Promise<void> } | undefined = $state();
  let active = $state(0);
  const first = $derived(firstIndexByLetter(artists.map((a) => a.name)));
  // The first artist of each letter shows it on its picture.
  const letters = $derived(new Map([...first].map(([letter, i]) => [artists[i].id, letter])));
  const columns = $derived([
    { label: m.artists_column_picture(), width: '48px', hideLabel: true },
    { label: m.artists_column_artist(), width: 'minmax(0, 1.4fr)', min: 140 },
    { label: m.artists_column_genre(), width: 'minmax(0, 120px)', min: 80, rank: 4 },
    { label: m.artists_column_albums(), width: '72px', numeric: true, rank: 1 },
    { label: m.artists_column_tracks(), width: '72px', numeric: true, rank: 2 },
    { label: m.artists_column_plays(), width: '96px', numeric: true, rank: 3 },
    { label: m.artists_column_last(), width: '130px', numeric: true, rank: 5 }
  ]);
  const href = (a: Artist) => resolve('/(app)/artists/[id]', { id: String(a.id) });
  const lastPlayed = (a: Artist) =>
    a.last_played_at ? formatRelative(new Date(a.last_played_at * 1000)) : m.artists_never();
</script>

<div class="with-index">
  <div class="box">
    {#if view === 'grid'}
      <VirtualGrid
        bind:this={grid}
        bind:active
        items={artists}
        label={m.nav_artists()}
        aspect={1.25}
        captionHeight={48}
      >
        {#snippet item(artist, tabindex)}
          <ArtistCard
            {artist}
            {me}
            {tabindex}
            {find}
            subtitle={artistMeta(artist)}
            letter={byName ? letters.get(artist.id) : undefined}
          />
        {/snippet}
      </VirtualGrid>
    {:else}
      <VirtualTable
        bind:this={table}
        bind:active
        rows={artists}
        {columns}
        label={m.nav_artists()}
        rowHeight={64}
      >
        {#snippet cell(artist, column, tabindex)}
          {#if column === 0}
            <span class="avatar">
              <ArtistImage
                id={artist.id}
                name={artistName(artist.name)}
                image={artist.image}
                size={64}
              />
              <button
                type="button"
                class="play"
                aria-label={m.action_play({ title: artistName(artist.name) })}
                onclick={() =>
                  void play({ kind: 'artist', id: artist.id, name: artistName(artist.name) })}
                {tabindex}
              >
                <Icon name="play" size={16} />
              </button>
            </span>
          {:else if column === 1}
            <a href={href(artist)} {tabindex}>{artistName(artist.name)}</a>
            {#if !artist.image}<span class="no-image">{m.artist_no_image()}</span>{/if}
          {:else if column === 2}
            {artist.genre ?? ''}
          {:else if column === 3}
            {formatNumber(artist.album_count)}
          {:else if column === 4}
            {formatNumber(artist.track_count)}
          {:else if column === 5}
            {formatNumber(artist.plays)}
          {:else}
            {lastPlayed(artist)}
          {/if}
        {/snippet}
      </VirtualTable>
    {/if}
  </div>
  {#if byName}
    <AlphabetIndex
      {first}
      current={artists[active] ? letterOf(artists[active].name) : undefined}
      label={m.artists_letters()}
      emptyLabel={m.artists_letter_empty()}
      onpick={(index) => (view === 'grid' ? grid?.focusItem(index) : table?.focusRow(index))}
    />
  {/if}
</div>

<style>
  .with-index {
    display: flex;
    gap: var(--space-6);
    align-items: flex-start;
  }

  .box {
    flex: 1;
    min-width: 0;
    height: max(480px, calc(100dvh - 160px));
  }

  .avatar {
    position: relative;
    display: block;
    width: 48px;
    height: 48px;
    border-radius: 50%;
    overflow: hidden;
  }

  .play {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    border: 0;
    border-radius: 50%;
    background: rgba(11, 11, 15, 0.6);
    color: var(--text);
    cursor: pointer;
    opacity: 0;
  }

  :global([role='row']:hover) .play,
  .play:focus-visible {
    opacity: 1;
  }

  a {
    font-weight: 600;
  }

  .no-image {
    margin-left: var(--space-2);
    color: var(--text-subtle);
    font-size: var(--font-size-sm);
  }
</style>
