<script lang="ts">
  import { resolve } from '$app/paths';
  import { menu } from '../actions/actions';
  import { playButton, playFrom, playOnClick } from '../actions/row';
  import type { components } from '../api/schema';
  import ContextMenu from '../components/ContextMenu.svelte';
  import Cover from '../components/Cover.svelte';
  import Icon from '../components/Icon.svelte';
  import { formatClock } from '../i18n/format';
  import { m } from '../paraglide/messages';
  import type { Me } from '../shell/session';
  import { trackCover } from './collab';

  type Track = components['schemas']['Track'];

  /**
   * "Brani più ascoltati": the five tracks of the artist the user played most, with a
   * bar of their plays against the first. A click on a row plays the list from there; a right click
   * opens the shared menu.
   */
  let { tracks, me }: { tracks: Track[]; me?: Me } = $props();

  const most = $derived(Math.max(1, ...tracks.map((t) => t.plays)));
</script>

<section aria-labelledby="top-title">
  <h2 id="top-title">{m.artist_top()}</h2>
  {#if tracks.length}
    <ol>
      {#each tracks as track, i (track.id)}
        {@const button = playButton(track)}
        <li>
          <ContextMenu {...menu({ kind: 'track', track }, me)}>
            <div
              class="row"
              class:off={button.off}
              {...playOnClick(track, () => playFrom(tracks, i))}
            >
              <span class="rank num" class:first={i === 0}>{i + 1}</span>
              <span class="art">
                <Cover src={trackCover(track)} seed={track.album} />
                <button
                  type="button"
                  class="play"
                  aria-label={button.label}
                  aria-disabled={button.off}
                >
                  <Icon name={button.icon} size={16} />
                </button>
              </span>
              <span class="title">
                <span>{track.title}</span>
                {#if track.guests.length}
                  <span class="with">
                    {m.artist_with({ names: track.guests.map((g) => g.name).join(', ') })}
                  </span>
                {/if}
              </span>
              <a class="album" href={resolve('/(app)/albums/[id]', { id: String(track.album_id) })}>
                {track.album}
              </a>
              <span class="plays">
                <span class="bar" aria-hidden="true">
                  <span style:width="{(track.plays / most) * 100}%"></span>
                </span>
                <span class="num">{m.plays_count({ count: track.plays })}</span>
              </span>
              <span class="num duration">{formatClock(track.duration_ms / 1000)}</span>
            </div>
          </ContextMenu>
        </li>
      {/each}
    </ol>
  {:else}
    <p class="empty">{m.artist_top_empty()}</p>
  {/if}
</section>

<style>
  ol {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .row {
    display: grid;
    grid-template-columns: 28px 48px minmax(0, 2fr) minmax(0, 1.2fr) 180px 56px;
    gap: var(--space-4);
    align-items: center;
    min-height: 64px;
    padding: 0 var(--space-3);
    border-radius: var(--radius-lg);
  }

  .row:not(.off) {
    cursor: pointer;
    user-select: none;
  }

  .row:hover,
  .row:focus-within {
    background: var(--white-05);
  }

  .rank {
    color: var(--text-subtle);
    font-weight: 600;
    text-align: center;
  }

  .rank.first {
    color: var(--accent);
  }

  .art {
    position: relative;
    width: 48px;
  }

  .art :global(.cover) {
    border-radius: var(--radius-md);
  }

  .play {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    border: 0;
    border-radius: var(--radius-md);
    background: rgba(11, 11, 15, 0.6);
    color: var(--text);
    cursor: pointer;
    opacity: 0;
  }

  .row:hover .play,
  .play:focus-visible {
    opacity: 1;
  }

  .title,
  .album {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .title {
    font-weight: 600;
  }

  .off .title {
    color: var(--text-subtle);
  }

  .off .play {
    cursor: not-allowed;
  }

  .with {
    margin-left: var(--space-2);
    color: var(--text-muted);
    font-weight: 400;
  }

  .album {
    color: var(--text-muted);
  }

  .plays {
    display: flex;
    gap: var(--space-3);
    align-items: center;
    color: var(--text-muted);
    font-size: var(--font-size-md);
  }

  .bar {
    flex: 1;
    height: 4px;
    border-radius: var(--radius-full);
    background: var(--white-08);
  }

  .bar span {
    display: block;
    height: 100%;
    border-radius: inherit;
    background: var(--accent);
  }

  .duration {
    color: var(--text-muted);
    text-align: right;
  }

  .empty {
    margin: 0;
    color: var(--text-muted);
  }

  @media (max-width: 800px) {
    .row {
      grid-template-columns: 28px 48px minmax(0, 1fr) 56px;
    }

    .album,
    .plays {
      display: none;
    }
  }
</style>
