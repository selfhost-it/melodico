<script lang="ts">
  import { resolve } from '$app/paths';
  import { menu } from '../actions/actions';
  import Favorite from '../actions/Favorite.svelte';
  import Rating from '../actions/Rating.svelte';
  import type { components } from '../api/schema';
  import ContextMenu from '../components/ContextMenu.svelte';
  import DropdownMenu from '../components/DropdownMenu.svelte';
  import Icon from '../components/Icon.svelte';
  import { formatClock, formatNumber, formatRelative } from '../i18n/format';
  import { m } from '../paraglide/messages';
  import type { Me } from '../shell/session';
  import TrackQuality from './TrackQuality.svelte';
  import type { AlbumColumn } from './tracks';

  type Track = components['schemas']['Track'];

  /**
   * A track of the album page: number or play, title over its artists and guests, the `columns` the
   * user chose ("Il tuo voto", plays, last play, length, quality), favorite and the shared menu. A
   * disabled track is dimmed and does not play; `current` is the track of the player, `playing`
   * whether it plays.
   */
  let {
    track,
    me,
    columns,
    stacked = false,
    current,
    playing,
    onplay
  }: {
    track: Track;
    me: Me | undefined;
    columns: AlbumColumn[];
    /** "Il tuo voto" under the title, where the table is too narrow for its column (a phone). */
    stacked?: boolean;
    current: boolean;
    playing: boolean;
    onplay: () => void;
  } = $props();

  const actions = $derived(menu({ kind: 'track', track }, me));
  const artists = $derived(track.artists.map((a) => a.name).join(', '));
  const guests = $derived(track.guests.map((a) => a.name).join(', '));
  const playLabel = $derived(
    track.disabled
      ? m.album_track_off_play({ title: track.title })
      : current && playing
        ? m.album_pause({ title: track.title })
        : m.action_play({ title: track.title })
  );
</script>

{#snippet playControl()}
  <div class="lead">
    <span class="number num" aria-hidden="true">
      {#if current}
        <span class="eq" class:paused={!playing}><span></span><span></span><span></span></span>
      {:else}
        {track.number}
      {/if}
    </span>
    <button
      type="button"
      class="play"
      aria-label={playLabel}
      aria-disabled={track.disabled}
      onclick={() => !track.disabled && onplay()}
    >
      <Icon name={current && playing ? 'pause' : 'play'} size={18} />
    </button>
  </div>
{/snippet}

{#snippet rating()}
  <div class="rating">
    <Rating kind="track" id={track.id} title={track.title} rating={track.rating} size={20} />
  </div>
{/snippet}

{#snippet titleCell()}
  <div class="title">
    <span class="name">
      <span class="text">{track.title}</span>
      {#if track.disabled}
        <span class="badge"><Icon name="disable" size={12} />{m.album_track_off()}</span>
      {/if}
    </span>
    {#if track.artists[0]}
      <a class="artists" href={resolve('/(app)/artists/[id]', { id: String(track.artists[0].id) })}>
        {guests ? m.tracks_with_guests({ artists, guests }) : artists}
      </a>
    {/if}
    {#if stacked}{@render rating()}{/if}
  </div>
{/snippet}

{#snippet rowActions()}
  <div class="actions">
    <Favorite kind="track" id={track.id} title={track.title} favorite={track.favorite} />
    <DropdownMenu label={m.action_more({ title: track.title })} {...actions} />
  </div>
{/snippet}

<li class="row" class:off={track.disabled} class:current>
  <ContextMenu {...actions}>
    <div class="cells">
      {@render playControl()}
      {@render titleCell()}
      {#each columns as column (column)}
        {#if column === 'rating'}
          {@render rating()}
        {:else if column === 'plays'}
          <span class="plays num">{formatNumber(track.plays)}</span>
        {:else if column === 'last_played'}
          <span class="last">
            {track.last_played_at
              ? formatRelative(new Date(track.last_played_at * 1000))
              : m.album_never()}
          </span>
        {:else if column === 'duration'}
          <span class="duration num">{formatClock(track.duration_ms / 1000)}</span>
        {:else if column === 'quality'}
          <TrackQuality {track} />
        {/if}
      {/each}
      {@render rowActions()}
    </div>
  </ContextMenu>
</li>

<style>
  .cells {
    display: grid;
    grid-template-columns: var(--album-columns);
    align-items: center;
    gap: var(--space-3);
    min-height: 60px;
    padding: 0 var(--space-3);
    border-radius: var(--radius-xl);
    transition: background var(--duration-fast) ease;
  }

  .row.current .cells {
    background: var(--white-06);
  }

  .cells:hover {
    background: var(--white-05);
  }

  .lead {
    position: relative;
    width: 44px;
    height: 44px;
    margin: 0 auto;
  }

  .number,
  .play {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
  }

  .number {
    font-size: var(--font-size-base);
    color: var(--text-muted);
  }

  .play {
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: var(--text);
    cursor: pointer;
    opacity: 0;
  }

  .cells:hover .play,
  .cells:focus-within .play {
    opacity: 1;
  }

  .cells:hover .number,
  .cells:focus-within .number {
    opacity: 0;
  }

  .eq {
    display: flex;
    align-items: flex-end;
    gap: 2px;
    height: 14px;
  }

  .eq span {
    width: 3px;
    height: 14px;
    background: var(--accent);
    transform-origin: bottom;
    animation: eq 0.9s ease-in-out infinite;
  }

  .eq span:nth-child(2) {
    animation-delay: -0.3s;
  }

  .eq span:nth-child(3) {
    animation-delay: -0.6s;
  }

  .eq.paused span {
    animation-play-state: paused;
  }

  @keyframes eq {
    0%,
    100% {
      transform: scaleY(0.3);
    }
    50% {
      transform: scaleY(1);
    }
  }

  .title {
    min-width: 0;
    display: flex;
    flex-direction: column;
  }

  .name {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    min-width: 0;
  }

  .text {
    font-size: var(--font-size-lg);
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .current .text {
    color: var(--accent);
  }

  .badge {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
    padding: 1px var(--space-2);
    border: 1px solid var(--white-18);
    border-radius: var(--radius-full);
    font-size: var(--font-size-xs);
    font-weight: 600;
    color: var(--text-3);
  }

  .plays,
  .last,
  .duration {
    font-size: var(--font-size-md);
    color: var(--text-muted);
  }

  .artists {
    align-self: flex-start;
    max-width: 100%;
    overflow: hidden;
    font-size: var(--font-size-sm);
    color: var(--text-muted);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .artists:hover {
    color: var(--text);
  }

  .plays,
  .duration {
    text-align: right;
  }

  .duration {
    color: var(--text-3);
  }

  .last {
    white-space: nowrap;
  }

  .rating {
    margin-left: -6px;
  }

  .rating :global(.star) {
    min-width: 32px;
    min-height: 40px;
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 2px;
  }

  /* The album page: a disabled track stays in grey, its menu as bright as ever. */
  .off .cells > :global(:not(.actions)),
  .off .actions > :global(:first-child) {
    opacity: 0.4;
    filter: grayscale(1);
  }

  .off .play {
    cursor: not-allowed;
  }

  .off .text {
    color: var(--text-subtle);
  }
</style>
