<script lang="ts">
  import { innerHeight } from 'svelte/reactivity/window';
  import { can } from '../actions/actions';
  import { shown } from '../actions/userdata.svelte';
  import type { components } from '../api/schema';
  import Icon from '../components/Icon.svelte';
  import { m } from '../paraglide/messages';
  import { appPlayer } from '../player/app';
  import { meQuery, prefsQuery } from '../shell/session';
  import { getTopBarHeight } from '../shell/topbar';
  import type { Album } from './album';
  import Columns from './Columns.svelte';
  import TrackRow from './TrackRow.svelte';
  import {
    ALBUM_COLUMNS,
    albumLayout,
    DEFAULT_COLUMNS,
    nextSort,
    preserveRatingFocus,
    sortTracks,
    type AlbumColumn,
    type Sort
  } from './tracks';

  type Track = components['schemas']['Track'];

  /**
   * "Brani" of the album page: the tracks by disc in album order, or all of them sorted
   * by title or last play; `top` keeps those of 4 stars and up. A row plays the list as shown. The
   * columns are those the user chose for every track list (`tracks_columns`).
   */
  let { album, top }: { album: Album; top: boolean } = $props();

  const me = meQuery();
  const prefs = prefsQuery();
  const player = appPlayer();
  let sort: Sort = $state('album');
  const contribute = $derived(can(me.data).contribute);

  const chosen = $derived(prefs.data?.tracks_columns ?? DEFAULT_COLUMNS);
  const labels: Record<AlbumColumn, () => string> = {
    rating: m.album_your_rating,
    plays: m.album_col_plays,
    last_played: m.album_col_last,
    duration: m.album_col_duration,
    quality: m.album_col_quality
  };
  /** The columns this user may show: "Il tuo voto" needs the right to rate. */
  const choices = $derived(
    (Object.keys(ALBUM_COLUMNS) as AlbumColumn[])
      .filter((c) => c !== 'rating' || contribute)
      .map((column) => ({ column, label: labels[column]() }))
  );
  // The columns that fit the width of the table; on a phone the stars go under the title.
  let table: HTMLDivElement;
  let width = $state(0);
  let titleHeight = $state(0);
  let titleBar = $state<HTMLDivElement>();
  let stuck = $state(false);
  const topbar = getTopBarHeight();
  $effect(() => {
    if (!titleBar || !topbar || !innerHeight.current) return;
    // Observe only the top bar and the first pixel below it. A fast scroll can move
    // the heading straight from the bottom edge to its pinned position.
    const bottom = topbar() + 1 - innerHeight.current;
    const observer = new IntersectionObserver(
      (entries) => (stuck = entries.at(-1)!.isIntersecting),
      { rootMargin: `0px 0px ${bottom}px` }
    );
    observer.observe(titleBar);
    return () => observer.disconnect();
  });
  const layout = $derived(
    albumLayout(
      choices.map((c) => c.column).filter((c) => chosen.includes(c)),
      width
    )
  );
  const columns = $derived(layout.columns);
  const widths = $derived(columns.map((c) => ALBUM_COLUMNS[c]));

  function resize(next: number) {
    const stacked = layout.stacked;
    width = next;
    if (stacked !== layout.stacked) void preserveRatingFocus(table);
  }

  /**
   * A track as the user sees it now, with the rating and the disabled state not yet confirmed; a track
   * without a number takes its place on the disc, whatever the sort.
   */
  const view = (t: Track, i: number): Track => ({
    ...t,
    number: t.number ?? i + 1,
    rating: shown('track', t.id, 'rating', t.rating ?? null),
    disabled: shown('track', t.id, 'disabled', t.disabled)
  });
  const keep = (t: Track) => !top || (t.rating ?? 0) >= 4;

  const groups = $derived.by(() => {
    if (sort !== 'album') {
      const all = album.discs.flatMap((d) => d.tracks.map(view)).filter(keep);
      return [{ disc: 0, tracks: sortTracks(all, sort) }];
    }
    return album.discs
      .map((d) => ({
        disc: album.disc_count > 1 ? d.number : 0,
        tracks: d.tracks.map(view).filter(keep)
      }))
      .filter((g) => g.tracks.length);
  });
  const list = $derived(groups.flatMap((g) => g.tracks));
  const playing = $derived(player.playing);

  /** Plays the list as shown from `track`; on the current track, pauses or resumes it. */
  function playFrom(track: Track) {
    if (player.queue.current?.id === track.id) return playing ? player.pause() : player.resume();
    player.play(list, list.indexOf(track));
  }

  const next: Record<Sort, () => string> = {
    album: m.album_sort_album,
    'title-asc': m.album_sort_title_asc,
    'title-desc': m.album_sort_title_desc,
    'last-recent': m.album_sort_last_recent,
    'last-oldest': m.album_sort_last_oldest
  };
  const sorted: Record<Sort, () => string> = {
    album: m.album_sort_album,
    'title-asc': m.album_sorted_title_asc,
    'title-desc': m.album_sorted_title_desc,
    'last-recent': m.album_sorted_last_recent,
    'last-oldest': m.album_sorted_last_oldest
  };
  const arrow = (column: 'title' | 'last') =>
    !sort.startsWith(column)
      ? 'chevrons-up-down'
      : sort === 'title-asc' || sort === 'last-recent'
        ? 'chevron-up'
        : 'chevron-down';
</script>

<section aria-labelledby="album-tracks">
  <div class="top" bind:this={titleBar} bind:offsetHeight={titleHeight}>
    <div class="section-title">
      <h2 id="album-tracks">{m.album_tracks()}</h2>
      {#if stuck}
        <span class="album-title" title={album.title} aria-hidden="true">{album.title}</span>
      {/if}
    </div>
    {#if sort !== 'album'}
      <button type="button" class="sorted" onclick={() => (sort = 'album')}>
        {sorted[sort]()}
        <span class="reset">{m.album_sort_album()}<Icon name="close" size={12} /></span>
      </button>
    {/if}
  </div>
  <div
    class="table"
    bind:this={table}
    bind:clientWidth={null, resize}
    style:--covered="calc(var(--topbar-height) + {titleHeight}px)"
    style:--album-columns={['56px', 'minmax(0, 1fr)', ...widths, '96px'].join(' ')}
  >
    <div class="head">
      <button
        type="button"
        class="sort number"
        aria-label={next.album()}
        aria-pressed={sort === 'album'}
        onclick={() => (sort = 'album')}
      >
        #
      </button>
      <button
        type="button"
        class="sort"
        aria-label={next[nextSort(sort, 'title')]()}
        aria-pressed={sort.startsWith('title')}
        onclick={() => (sort = nextSort(sort, 'title'))}
      >
        {m.album_col_title()}<Icon name={arrow('title')} size={14} />
      </button>
      {#each columns as column (column)}
        {#if column === 'last_played'}
          <button
            type="button"
            class="sort"
            aria-label={next[nextSort(sort, 'last')]()}
            aria-pressed={sort.startsWith('last')}
            onclick={() => (sort = nextSort(sort, 'last'))}
          >
            {labels[column]()}<Icon name={arrow('last')} size={14} />
          </button>
        {:else}
          <span class:end={column === 'plays' || column === 'duration'}>{labels[column]()}</span>
        {/if}
      {/each}
      <span class="pick"><Columns shown={chosen} {choices} /></span>
    </div>
    {#each groups as group (group.disc)}
      {#if group.disc}<h3>{m.album_disc({ number: group.disc })}</h3>{/if}
      <ol>
        {#each group.tracks as track (track.id)}
          <TrackRow
            {track}
            me={me.data}
            {columns}
            stacked={layout.stacked}
            current={player.queue.current?.id === track.id}
            {playing}
            onplay={() => playFrom(track)}
          />
        {/each}
      </ol>
    {:else}
      <p class="empty">{m.album_filter_empty()}</p>
    {/each}
  </div>
</section>

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .top {
    position: sticky;
    z-index: 20;
    top: var(--topbar-height);
    /* Cover the negative margin of the column picker as it scrolls past. */
    margin-inline: -12px;
    padding: var(--space-2) 12px;
    background: var(--bg);
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--space-4);
  }

  .section-title {
    display: flex;
    flex: 1 1 190px;
    align-items: baseline;
    gap: var(--space-3);
    min-width: 0;
  }

  .album-title {
    overflow: hidden;
    color: var(--text-muted);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  h2 {
    margin: 0;
    font-family: var(--font-display);
    font-size: var(--font-size-h2);
    line-height: 1;
    font-weight: 700;
    letter-spacing: var(--tracking-display);
  }

  .sorted {
    min-height: 36px;
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: 0 var(--space-2) 0 14px;
    border: 1px solid var(--white-14);
    border-radius: var(--radius-full);
    background: transparent;
    color: var(--text-2);
    font: inherit;
    font-size: var(--font-size-md);
    cursor: pointer;
  }

  .sorted:hover {
    background: var(--white-08);
  }

  .reset {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
    padding: 3px var(--space-2);
    border-radius: var(--radius-full);
    background: var(--white-08);
    font-size: var(--font-size-sm);
    font-weight: 600;
  }

  .head {
    display: grid;
    grid-template-columns: var(--album-columns);
    align-items: center;
    gap: var(--space-3);
    padding: 0 var(--space-3) 10px;
    border-bottom: 1px solid var(--white-12);
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: var(--tracking-label);
    text-transform: uppercase;
    color: var(--text-subtle);
  }

  .head .end {
    text-align: right;
  }

  .pick {
    display: flex;
    justify-content: flex-end;
  }

  .pick :global(.columns-trigger) {
    margin: -12px 0 -8px;
  }

  .sort {
    height: 32px;
    margin: -8px 0 -8px -6px;
    padding: 0 6px;
    display: flex;
    align-items: center;
    gap: 5px;
    border: 0;
    border-radius: var(--radius-md);
    background: transparent;
    color: inherit;
    font: inherit;
    letter-spacing: inherit;
    text-transform: inherit;
    cursor: pointer;
  }

  .sort.number {
    margin-left: 0;
    justify-content: center;
  }

  .sort:hover,
  .sort[aria-pressed='true'] {
    color: var(--text);
  }

  .sort:hover {
    background: var(--white-05);
  }

  h3 {
    margin: var(--space-4) 0 var(--space-1);
    padding: 0 var(--space-3);
    font-size: var(--font-size-sm);
    font-weight: 600;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--text-3);
  }

  ol {
    list-style: none;
    margin: var(--space-2) 0 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .empty {
    margin: var(--space-6) var(--space-3);
    color: var(--text-muted);
  }
</style>
