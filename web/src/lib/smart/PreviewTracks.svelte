<script lang="ts">
  import { resolve } from '$app/paths';
  import { playButton, playFrom, playOnClick } from '../actions/row';
  import Cover from '../components/Cover.svelte';
  import Icon from '../components/Icon.svelte';
  import { formatClock, formatDuration, formatNumber } from '../i18n/format';
  import { m } from '../paraglide/messages';
  import { appPlayer } from '../player/app';
  import { qualityOf } from '../tracks/quality';
  import { orderLabel } from './labels';
  import type { SmartPreview } from './queries';
  import type { SmartRules } from './rules';
  import Stars from './Stars.svelte';

  /**
   * "Brani della playlist": the tracks the rules give now, the first `shown`,
   * with "Mostra altri"; or why there are none. A click on a row plays it.
   */
  let {
    preview,
    rules,
    shown,
    failed,
    onmore
  }: {
    preview: SmartPreview | undefined;
    rules: SmartRules;
    shown: number;
    failed: boolean;
    onmore: (limit: number) => void;
  } = $props();

  // shortcut: the preview asks for at most 500 tracks (the limit of the API); past them, "Mostra
  // altri" stops. Page through with offset if a preview ever needs more.
  const MAX = 500;
  const player = appPlayer();
  const total = $derived(preview?.total ?? 0);
  const tracks = $derived(preview?.tracks ?? []);
  const stats = $derived.by(() => {
    if (!preview) return '';
    const parts = {
      tracks: m.tracks_count({ count: total }),
      duration: formatDuration(preview.duration_ms / 1000),
      order: orderLabel(rules.order)
    };
    return preview.matched > total
      ? m.smart_preview_stats_limited({ ...parts, matched: formatNumber(preview.matched) })
      : m.smart_preview_stats(parts);
  });
  const more = $derived(Math.min(40, total - shown, MAX - shown));
</script>

<section class="preview" aria-labelledby="smart-preview">
  <div class="head">
    <h2 id="smart-preview">{m.playlist_table()}</h2>
    <p class="note">{stats}</p>
  </div>
  {#if failed}
    <p class="note" role="alert">{m.smart_preview_failed()}</p>
  {:else if tracks.length}
    <div class="table" role="table" aria-label={m.playlist_table()}>
      <div class="row header" role="row">
        <span role="columnheader">{m.column_number()}</span>
        <span role="columnheader">{m.column_title()}</span>
        <span role="columnheader" class="wide">{m.column_album()}</span>
        <span role="columnheader">{m.smart_col_rating()}</span>
        <span role="columnheader" class="end">{m.album_col_plays()}</span>
        <span role="columnheader" class="end">{m.column_duration()}</span>
        <span role="columnheader" class="wide">{m.album_col_quality()}</span>
      </div>
      {#each tracks as track, i (track.id)}
        {@const quality = qualityOf(track.quality, track.file_size)}
        {@const button = playButton(track)}
        <div
          class="row"
          role="row"
          class:off={button.off}
          class:current={player.queue.current?.id === track.id}
          {...playOnClick(track, () => playFrom(tracks, i))}
        >
          <span role="cell" class="number">
            <span class="no">{i + 1}</span>
            <button type="button" class="play" aria-label={button.label} aria-disabled={button.off}>
              <Icon name={button.icon} size={16} />
            </button>
          </span>
          <span role="cell" class="title">
            <span class="art">
              <Cover
                src={track.cover_hash
                  ? `/api/images/album/${track.album_id}?size=64&v=${track.cover_hash}`
                  : undefined}
                seed={track.album}
              />
            </span>
            <span class="text">
              <span class="name">{track.title}</span>
              <span class="muted">{track.artists.map((a) => a.name).join(', ')}</span>
            </span>
          </span>
          <span role="cell" class="wide">
            <a href={resolve('/(app)/albums/[id]', { id: String(track.album_id) })}>
              {track.album}
            </a>
          </span>
          <span role="cell"><Stars rating={track.rating} /></span>
          <span role="cell" class="end num muted">{formatNumber(track.plays)}</span>
          <span role="cell" class="end num muted">{formatClock(track.duration_ms / 1000)}</span>
          <span role="cell" class="wide muted">
            {quality.codec}{quality.depth ? ` ${quality.depth}` : ''}
          </span>
        </div>
      {/each}
    </div>
    {#if tracks.length < total}
      <div class="more">
        <p class="note">
          {m.smart_preview_shown({
            shown: formatNumber(tracks.length),
            total: formatNumber(total)
          })}
        </p>
        {#if more > 0}
          <button type="button" class="btn btn-secondary" onclick={() => onmore(shown + more)}>
            {m.smart_preview_more({ count: more })}
          </button>
        {/if}
      </div>
    {/if}
  {:else if preview}
    <p class="note">{m.smart_preview_empty()}</p>
  {/if}
</section>

<style>
  .head {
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

  .note {
    margin: 0;
    color: var(--text-muted);
    font-size: var(--font-size-md);
  }

  .row {
    display: grid;
    grid-template-columns: 40px minmax(0, 1.6fr) minmax(0, 1fr) 96px 64px 64px 110px;
    align-items: center;
    gap: var(--space-4);
    min-height: 56px;
    padding: 0 var(--space-2);
    border-radius: var(--radius-md);
  }

  .row:not(.header):hover,
  .row:focus-within,
  .row.current {
    background: var(--white-05);
  }

  .row:not(.header, .off) {
    cursor: pointer;
    user-select: none;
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

  .row:hover .no,
  .number:focus-within .no {
    visibility: hidden;
  }

  .current .name {
    color: var(--accent);
  }

  .off .name {
    color: var(--text-subtle);
  }

  .off .play {
    cursor: not-allowed;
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
  .muted,
  .wide {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .muted,
  .wide a {
    color: var(--text-muted);
    font-size: var(--font-size-md);
  }

  .end {
    text-align: right;
  }

  .more {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    margin-top: var(--space-4);
  }

  @media (max-width: 720px) {
    .row {
      grid-template-columns: 32px minmax(0, 1fr) 96px 56px;
    }

    .wide,
    .row > :nth-child(5) {
      display: none;
    }
  }
  @media (max-width: 480px) {
    .row {
      grid-template-columns: 28px minmax(0, 1fr) 80px 48px;
      gap: var(--space-2);
    }
    .art {
      display: none;
    }
  }
</style>
