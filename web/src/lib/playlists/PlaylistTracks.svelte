<script lang="ts">
  import { page } from '$app/state';
  import { resolve } from '$app/paths';
  import { can } from '../actions/actions';
  import { playButton, playFrom, playOnClick } from '../actions/row';
  import Cover from '../components/Cover.svelte';
  import DropdownMenu from '../components/DropdownMenu.svelte';
  import Icon from '../components/Icon.svelte';
  import { formatClock } from '../i18n/format';
  import { m } from '../paraglide/messages';
  import { appPlayer } from '../player/app';
  import type { Me } from '../shell/session';
  import { orderNote } from '../smart/labels';
  import Stars from '../smart/Stars.svelte';
  import { addedOn, queueIndex, tracksIn } from './page';
  import { markPlayed, type Playlist } from './queries';
  import { PlaylistRows } from './rows.svelte';

  /**
   * The tracks of a playlist page, in order. The owner of a manual playlist moves them from the menu
   * of each row, by dragging a row, or with Alt+ArrowUp and Alt+ArrowDown (the focus follows), and
   * takes them out, with "Annulla" in the toast. A click on a row plays it; a track disabled or gone
   * from the library shows greyed out and does not play. A smart playlist shows the rating of its tracks
   * and its order.
   */
  let { playlist, me }: { playlist: Playlist; me: Me | undefined } = $props();

  const rows = new PlaylistRows(
    () => playlist,
    () => can(me).contribute
  );
  const available = $derived(tracksIn(rows.entries));
  const player = appPlayer();

  // The target may be far below the fold and can move while this page loads.
  $effect(() => {
    const target = page.url.hash.match(/^#entry-(\d+)$/)?.[1];
    if (!target || !playlist.mine) return;
    const frame = requestAnimationFrame(() => {
      const row = document.getElementById('entry-' + target);
      row?.focus({ preventScroll: true });
      row?.scrollIntoView({ block: 'center' });
    });
    return () => cancelAnimationFrame(frame);
  });

  function play(index: number) {
    const start = queueIndex(rows.entries, index);
    if (start !== undefined && playFrom(available, start)) void markPlayed(playlist.id);
  }
</script>

<section class="tracks" aria-labelledby="playlist-tracks">
  <div class="tracks-head">
    <h2 id="playlist-tracks">{m.nav_tracks()}</h2>
    {#if playlist.mine && playlist.unavailable_count}
      <a
        class="missing"
        href={resolve('/(app)/playlists/[id]/unavailable', { id: String(playlist.id) })}
      >
        {m.playlist_missing_count({ count: playlist.unavailable_count })}
      </a>
    {/if}
    {#if playlist.kind === 'manual'}
      <p class="note">
        {rows.editable ? m.playlist_order_custom() : m.playlist_order_by({ owner: playlist.owner })}
      </p>
    {:else if playlist.smart}
      <p class="note">{orderNote(playlist.smart.order, playlist.smart.limit)}</p>
    {/if}
  </div>
  {#if rows.entries.length}
    <div class="table" role="table" aria-label={m.playlist_table()} {@attach rows.attach}>
      <div class="row header" role="row">
        <span role="columnheader">{m.column_number()}</span>
        <span role="columnheader">{m.column_title()}</span>
        <span role="columnheader" class="wide">{m.column_album()}</span>
        <span role="columnheader" class="wide">
          {playlist.smart ? m.smart_col_rating() : m.column_added()}
        </span>
        <span role="columnheader" class="time">{m.column_duration()}</span>
        <span role="columnheader"><span class="visually-hidden">{m.column_actions()}</span></span>
      </div>
      {#each rows.entries as entry, i (i)}
        {@const track = entry.track}
        {@const button = track && playButton(track)}
        {@const current = !!track && player.queue.current?.id === track.id}
        <div
          class="row"
          class:off={!button || button.off}
          class:current
          role="row"
          aria-current={current || undefined}
          data-index={i}
          id={entry.entry_id ? 'entry-' + entry.entry_id : undefined}
          tabindex={entry.entry_id ? -1 : undefined}
          draggable={rows.editable}
          {...playOnClick(track, () => play(i))}
        >
          <span role="cell" class="number">
            <span class="no">{i + 1}</span>
            {#if button}
              <button
                type="button"
                class="play"
                aria-label={button.label}
                aria-disabled={button.off}
              >
                <Icon name={button.icon} size={16} />
              </button>
            {/if}
          </span>
          <span role="cell" class="title">
            <span class="art">
              <Cover
                src={track?.cover_hash
                  ? `/api/images/album/${track.album_id}?size=64&v=${track.cover_hash}`
                  : undefined}
                seed={track?.album ?? ''}
              />
            </span>
            <span class="text">
              <span class="name">
                {track?.title ??
                  entry.unavailable?.title ??
                  (entry.unavailable ? m.playlist_missing_unknown() : m.playlist_unavailable())}
              </span>
              {#if track}
                <span class="artists">
                  {#each track.artists as artist, a (artist.id)}{a > 0 ? ', ' : ''}<a
                      href={resolve('/(app)/artists/[id]', { id: String(artist.id) })}
                    >
                      {artist.name}
                    </a>{/each}
                </span>
              {:else if entry.unavailable}
                {#if entry.unavailable.artist}<span class="artists">
                    {entry.unavailable.artist}
                  </span>{/if}
                <span class="status">
                  {entry.unavailable.removed
                    ? m.playlist_missing_removed()
                    : m.playlist_missing_temporary()}
                </span>
              {/if}
            </span>
          </span>
          <span role="cell" class="wide">
            {#if track}
              <a href={resolve('/(app)/albums/[id]', { id: String(track.album_id) })}>
                {track.album}
              </a>
            {/if}
          </span>
          <span role="cell" class="wide muted">
            {#if !playlist.smart}{addedOn(entry.added_at)}{:else if track}<Stars
                rating={track.rating}
              />{/if}
          </span>
          <span role="cell" class="time muted">
            {track ? formatClock(track.duration_ms / 1000) : ''}
          </span>
          <span role="cell" class="actions">
            {#if rows.editable}
              <DropdownMenu label={m.action_menu({ title: rows.title(i) })} items={rows.menu(i)} />
            {/if}
          </span>
        </div>
      {/each}
    </div>
  {:else}
    <p class="empty">{m.playlist_empty()}</p>
  {/if}
  <p class="visually-hidden" aria-live="polite">{rows.announcement}</p>
</section>

<style>
  .tracks-head {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--space-2) var(--space-4);
    margin-bottom: var(--space-4);
  }

  h2 {
    margin: 0;
    font-size: var(--font-size-h4);
  }

  .missing {
    color: var(--accent);
    font-size: var(--font-size-md);
    text-decoration: underline;
  }

  .status {
    color: var(--text-muted);
    font-size: var(--font-size-sm);
  }

  .row:focus {
    outline: 2px solid var(--accent);
  }

  .note,
  .empty {
    margin: 0;
    color: var(--text-muted);
    font-size: var(--font-size-md);
  }

  .row {
    display: grid;
    grid-template-columns: 40px minmax(0, 1.6fr) minmax(0, 1fr) 120px 64px 44px;
    align-items: center;
    gap: var(--space-4);
    min-height: 56px;
    padding: 0 var(--space-2);
    border-radius: var(--radius-md);
  }

  .row:not(.header):hover,
  .row:focus-within {
    background: var(--white-05);
  }

  .header {
    min-height: 36px;
    border-bottom: 1px solid var(--white-08);
    border-radius: 0;
    color: var(--text-subtle);
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: var(--tracking-label);
    text-transform: uppercase;
  }

  .row[draggable='true'] {
    cursor: grab;
  }

  .row:not(.header, .off) {
    cursor: pointer;
    user-select: none;
  }

  .actions {
    cursor: auto;
  }

  .number {
    position: relative;
    display: grid;
    place-items: center;
    color: var(--text-subtle);
  }

  .play {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: var(--text);
    cursor: pointer;
    opacity: 0;
  }

  .row:hover .play,
  .play:focus-visible {
    opacity: 1;
  }

  .row:hover .no:has(+ .play),
  .number:focus-within .no {
    visibility: hidden;
  }

  .row.current {
    background: var(--white-06);
  }

  .current .no,
  .current .name {
    color: var(--accent);
  }

  .title {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    min-width: 0;
  }

  .art {
    flex: none;
    width: 44px;
  }

  .art :global(.cover) {
    border-radius: var(--radius-sm);
    box-shadow: none;
  }

  .text {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .name,
  .artists,
  .wide {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .artists,
  .muted,
  .wide a {
    color: var(--text-muted);
    font-size: var(--font-size-md);
  }

  .artists a {
    color: inherit;
  }

  .time {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }

  .off .name {
    color: var(--text-subtle);
    font-style: italic;
  }

  .off .play {
    cursor: not-allowed;
  }

  @media (max-width: 720px) {
    .row {
      grid-template-columns: 32px minmax(0, 1fr) 56px 44px;
    }

    .wide {
      display: none;
    }
  }
</style>
