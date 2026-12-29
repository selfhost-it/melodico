<script lang="ts">
  import { resolve } from '$app/paths';
  import Cover from '../components/Cover.svelte';
  import Icon from '../components/Icon.svelte';
  import { m } from '../paraglide/messages';
  import { playItem } from '../player/start';
  import { playlistCoverUrl } from './cover';
  import { playlistMeta } from './meta';
  import type { PlaylistSummary } from './queries';

  /**
   * A playlist in the list: its cover with the badge of a smart playlist and
   * "Riproduci", its name linked to its page, the tracks and when it changed, and whose it is when
   * another user shares it.
   */
  let { playlist }: { playlist: PlaylistSummary } = $props();
</script>

<li class="card">
  <div class="art">
    <Cover src={playlistCoverUrl(playlist, 512)} seed={playlist.name} />
    {#if playlist.kind === 'smart'}
      <span class="smart"><Icon name="smart" size={14} />{m.playlist_smart()}</span>
    {/if}
    {#if playlist.track_count > 0}
      <button
        type="button"
        class="play"
        aria-label={m.action_play({ title: playlist.name })}
        onclick={() => void playItem({ kind: 'playlist', id: playlist.id, target: playlist.id })}
      >
        <Icon name="play" size={22} />
      </button>
    {/if}
  </div>
  <a class="name" href={resolve('/(app)/playlists/[id]', { id: String(playlist.id) })}>
    {playlist.name}
  </a>
  <p class="meta">{playlistMeta(playlist)}</p>
  {#if playlist.mine && playlist.unavailable_count}
    <a
      class="missing"
      href={resolve('/(app)/playlists/[id]/unavailable', { id: String(playlist.id) })}
    >
      {m.playlist_missing_count({ count: playlist.unavailable_count })}
    </a>
  {/if}
  {#if !playlist.mine}
    <p class="sub">{m.playlist_shared_by({ owner: playlist.owner })}</p>
  {/if}
</li>

<style>
  .card {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .art {
    position: relative;
    margin-bottom: 8px;
  }

  .smart {
    position: absolute;
    top: 10px;
    left: 10px;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 4px 9px 4px 7px;
    border-radius: var(--radius-full);
    background: rgba(11, 11, 15, 0.82);
    color: var(--text);
    font-size: var(--font-size-xs);
    font-weight: 700;
    letter-spacing: 0.04em;
  }

  .smart :global(svg) {
    color: var(--accent);
  }

  .play {
    position: absolute;
    z-index: 2;
    right: 12px;
    bottom: 12px;
    display: grid;
    place-items: center;
    width: 48px;
    height: 48px;
    border: 0;
    border-radius: 50%;
    background: var(--accent);
    color: var(--on-accent);
    box-shadow: var(--shadow-button);
    cursor: pointer;
    opacity: 0;
    transform: translateY(8px) scale(0.9);
    transition:
      opacity 0.2s ease,
      transform var(--duration-medium) var(--ease-out);
  }

  .card:hover .play,
  .card:focus-within .play {
    opacity: 1;
    transform: none;
  }

  @media (hover: none) {
    .play {
      opacity: 1;
      transform: none;
    }
  }

  .name {
    overflow: hidden;
    color: var(--text);
    font-size: var(--font-size-lg);
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* The whole card opens the playlist; "Riproduci" stays above. */
  .name::after {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: var(--radius-xl);
  }

  .card:hover .name {
    text-decoration: underline;
    text-underline-offset: 3px;
  }

  .missing {
    position: relative;
    align-self: flex-start;
    padding: var(--space-1) 0;
    font-size: var(--font-size-sm);
    color: var(--accent);
    text-decoration: underline;
    text-underline-offset: 3px;
  }

  .meta,
  .sub {
    margin: 0;
  }

  .sub {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* Its end is when the playlist changed: it wraps rather than lose it. */
  .meta {
    color: var(--text-muted);
    font-size: var(--font-size-md);
  }

  .sub {
    color: var(--text-subtle);
    font-size: var(--font-size-sm);
  }
</style>
