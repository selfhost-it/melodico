<script lang="ts">
  import { menu } from '../actions/actions';
  import { playButton, playFrom, playOnClick } from '../actions/row';
  import type { components } from '../api/schema';
  import ContextMenu from '../components/ContextMenu.svelte';
  import Cover from '../components/Cover.svelte';
  import Icon from '../components/Icon.svelte';
  import { m } from '../paraglide/messages';
  import type { Me } from '../shell/session';
  import { collaboration, trackCover } from './collab';

  type Track = components['schemas']['Track'];

  /**
   * "Collaborazioni": the tracks where the artist is a guest, a main artist on an
   * album of another artist, or a main artist with a guest, the newest first. A click on one plays the
   * list from there.
   */
  let { tracks, artist, me }: { tracks: Track[]; artist: number; me?: Me } = $props();
</script>

<section aria-labelledby="collab-title">
  <h2 id="collab-title">{m.artist_collabs()}</h2>
  <ul>
    {#each tracks as track, i (track.id)}
      {@const { kind, line } = collaboration(track, artist)}
      {@const button = playButton(track)}
      <li>
        <ContextMenu {...menu({ kind: 'track', track }, me)}>
          <div
            class="row"
            class:off={button.off}
            {...playOnClick(track, () => playFrom(tracks, i))}
          >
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
            <span class="text">
              <span class="title">{track.title}</span>
              <span class="line">{line}</span>
            </span>
            {#if kind}<span class="kind">{kind}</span>{/if}
          </div>
        </ContextMenu>
      </li>
    {/each}
  </ul>
</section>

<style>
  ul {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(320px, 100%), 1fr));
    gap: var(--space-2) var(--space-6);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .row {
    display: flex;
    gap: var(--space-4);
    align-items: center;
    min-height: 64px;
    padding: var(--space-2) var(--space-3);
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

  .art {
    position: relative;
    flex: none;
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

  .text {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }

  .title,
  .line {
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

  .line {
    color: var(--text-muted);
    font-size: var(--font-size-md);
  }

  .kind {
    flex: none;
    padding: 2px var(--space-2);
    border: 1px solid var(--white-14);
    border-radius: var(--radius-full);
    color: var(--text-2);
    font-size: var(--font-size-sm);
  }
</style>
