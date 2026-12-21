<script lang="ts">
  import { resolve } from '$app/paths';
  import { tick } from 'svelte';
  import Cover from '../components/Cover.svelte';
  import DropdownMenu from '../components/DropdownMenu.svelte';
  import Icon from '../components/Icon.svelte';
  import { toast } from '../components/toast.svelte';
  import { formatClock } from '../i18n/format';
  import { m } from '../paraglide/messages';
  import { appPlayer } from '../player/app';
  import { orderNote } from '../smart/labels';
  import Stars from '../smart/Stars.svelte';
  import { addTracks, change, moveTrack, removeAt } from './edit';
  import { addedOn, keyMove, moved, rowMenu, tracksIn } from './page';
  import { markPlayed, type Playlist } from './queries';

  /**
   * The tracks of a playlist page, in order. The owner of a manual playlist moves them from the menu
   * of each row, by dragging a row, or with Alt+ArrowUp and Alt+ArrowDown (the focus follows), and
   * takes them out, with "Annulla" in the toast. A track gone from the library shows greyed out. A
   * smart playlist shows the rating of its tracks and its order.
   */
  let { playlist }: { playlist: Playlist } = $props();

  const editable = $derived(playlist.mine && playlist.kind === 'manual');
  // The rows as shown: a change shows at once, and the reload of the playlist confirms it.
  let rows = $derived(playlist.tracks);
  const available = $derived(tracksIn(rows));
  const player = appPlayer();
  let table: HTMLElement | undefined = $state();
  let dragged: number | undefined;
  let said = $state('');

  const titleOf = (i: number) => rows[i].track?.title ?? m.playlist_unavailable();

  async function move(from: number, to: number) {
    if (from === to) return;
    const title = titleOf(from);
    rows = moved(rows, from, to);
    said = m.playlist_moved({ title, position: to + 1 });
    if (!(await change(() => moveTrack(playlist.id, from, to)))) rows = playlist.tracks;
  }

  async function remove(index: number) {
    const entry = rows[index];
    const title = titleOf(index);
    rows = rows.filter((_, i) => i !== index);
    if (!(await change(() => removeAt(playlist.id, index)))) {
      rows = playlist.tracks;
      return;
    }
    // The server adds back only tracks in the library: no "Annulla" for an unavailable one.
    const undo = () => void change(() => addTracks(playlist.id, [entry.track_id], index));
    toast(
      m.playlist_removed({ title }),
      6000,
      entry.track ? { label: m.undo(), run: undo } : undefined
    );
  }

  function play(index: number) {
    const track = rows[index].track;
    if (track && player.play(available, available.indexOf(track))) void markPlayed(playlist.id);
  }

  const items = (i: number) =>
    rowMenu(
      i,
      rows.length,
      (from, to) => void move(from, to),
      (at) => void remove(at)
    );

  const indexOf = (target: EventTarget | null) => {
    const row = (target as HTMLElement | null)?.closest<HTMLElement>('[data-index]');
    return row ? Number(row.dataset.index) : undefined;
  };
  const controls = (row: Element) => [...row.querySelectorAll<HTMLElement>('a, button')];

  // Keys and drags reach the rows through the table: its rows are not controls themselves. The keys
  // in the capture phase, before the control of the row: the menu button opens on any ArrowDown.
  $effect(() => {
    if (!table || !editable) return;
    const el = table;
    const keydown = async (event: KeyboardEvent) => {
      const from = indexOf(event.target);
      const to = from === undefined ? undefined : keyMove(event, from, rows.length);
      if (from === undefined || to === undefined) return;
      event.preventDefault();
      event.stopPropagation();
      const part = controls(el.querySelector(`[data-index="${from}"]`)!).indexOf(
        event.target as HTMLElement
      );
      void move(from, to);
      await tick();
      controls(el.querySelector(`[data-index="${to}"]`)!)[part]?.focus();
    };
    const dragstart = (event: DragEvent) => {
      dragged = indexOf(event.target);
      event.dataTransfer?.setData('text/plain', String(dragged));
      if (event.dataTransfer) event.dataTransfer.effectAllowed = 'move';
    };
    const dragover = (event: DragEvent) => {
      if (dragged !== undefined) event.preventDefault();
    };
    const drop = (event: DragEvent) => {
      const to = indexOf(event.target);
      if (dragged === undefined || to === undefined) return;
      event.preventDefault();
      void move(dragged, to);
      dragged = undefined;
    };
    const dragend = () => (dragged = undefined);
    // dragenter too: until its next dragover, WebKit drops by it, and a quick release dropped nothing.
    const on = { dragstart, dragenter: dragover, dragover, drop, dragend } as unknown as Record<
      string,
      EventListener
    >;
    el.addEventListener('keydown', keydown, true);
    for (const [name, listener] of Object.entries(on)) el.addEventListener(name, listener);
    return () => {
      el.removeEventListener('keydown', keydown, true);
      for (const [name, listener] of Object.entries(on)) el.removeEventListener(name, listener);
    };
  });
</script>

<section class="tracks" aria-labelledby="playlist-tracks">
  <div class="tracks-head">
    <h2 id="playlist-tracks">{m.nav_tracks()}</h2>
    {#if playlist.kind === 'manual'}
      <p class="note">
        {editable ? m.playlist_order_custom() : m.playlist_order_by({ owner: playlist.owner })}
      </p>
    {:else if playlist.smart}
      <p class="note">{orderNote(playlist.smart.order, playlist.smart.limit)}</p>
    {/if}
  </div>
  {#if rows.length}
    <div class="table" role="table" aria-label={m.playlist_table()} bind:this={table}>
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
      {#each rows as entry, i (i)}
        {@const track = entry.track}
        {@const current = !!track && player.queue.current?.id === track.id}
        <div
          class="row"
          class:off={!track}
          class:current
          role="row"
          aria-current={current || undefined}
          data-index={i}
          draggable={editable}
        >
          <span role="cell" class="number">
            <span class="no">{i + 1}</span>
            {#if track}
              <button
                type="button"
                class="play"
                aria-label={m.action_play({ title: track.title })}
                onclick={() => play(i)}
              >
                <Icon name="play" size={16} />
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
              <span class="name">{track?.title ?? m.playlist_unavailable()}</span>
              {#if track}
                <span class="artists">
                  {#each track.artists as artist, a (artist.id)}{a > 0 ? ', ' : ''}<a
                      href={resolve('/(app)/artists/[id]', { id: String(artist.id) })}
                    >
                      {artist.name}
                    </a>{/each}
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
            {#if editable}
              <DropdownMenu label={m.action_menu({ title: titleOf(i) })} items={items(i)} />
            {/if}
          </span>
        </div>
      {/each}
    </div>
  {:else}
    <p class="empty">{m.playlist_empty()}</p>
  {/if}
  <p class="visually-hidden" aria-live="polite">{said}</p>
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
    color: var(--text-disabled);
    font-style: italic;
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
