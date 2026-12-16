<script lang="ts">
  import { resolve } from '$app/paths';
  import { currentAlbum, nowOf } from '../albums/now';
  import type { components } from '../api/schema';
  import Cover from '../components/Cover.svelte';
  import { artistName } from '../i18n/names';
  import { m } from '../paraglide/messages';
  import { tracksOf } from '../player/sources';
  import { appPlayer } from '../player/app';
  import { albumCover } from './home';
  import RoundPlay from './RoundPlay.svelte';
  import Tile from './Tile.svelte';

  type Resume = components['schemas']['Resume'];

  /**
   * "Riprendi" (without audiobooks): the album of the saved queue, with the share of it played as a
   * percentage and a bar. While the album plays the tile says "In ascolto" and its button pauses;
   * paused, the button goes on from there. Else it goes on where the player stopped, which holds the
   * saved queue, or plays the album from that track.
   * The audiobook comes with the audiobooks.
   */
  let { resume }: { resume?: Resume | null } = $props();
  const at = $derived(resume ? nowOf(resume.id, currentAlbum()) : undefined);

  async function play(album: Resume) {
    const player = appPlayer();
    if (at === 'playing') return player.pause();
    if (at === 'paused' || player.engine.track?.id === album.track_id) return player.resume();
    const tracks = await tracksOf({ kind: 'album', id: album.id, target: album.id });
    player.play(
      tracks,
      Math.max(
        0,
        tracks.findIndex((t) => t.id === album.track_id)
      )
    );
  }
</script>

<Tile label={at === 'playing' ? m.albums_now_playing() : m.home_resume()} span={5}>
  {#snippet aside()}
    {#if resume}<span class="percent num">{resume.percent}%</span>{/if}
  {/snippet}
  {#if resume}
    <div class="row">
      <span class="art">
        <Cover src={albumCover(resume.id, resume.cover_hash, 256)} seed={resume.title} />
      </span>
      <div class="text">
        <h3 title={resume.title}>
          <a href={resolve('/(app)/albums/[id]', { id: String(resume.id) })}>{resume.title}</a>
        </h3>
        {#if resume.artist}<p>{artistName(resume.artist)}</p>{/if}
        <p class="track">
          {m.home_resume_track({ number: resume.track_number, count: resume.track_count })}
        </p>
        <div class="bar" aria-hidden="true">
          <div style:width="{resume.percent}%"></div>
        </div>
      </div>
      <RoundPlay
        label={at === 'playing'
          ? m.action_pause({ title: resume.title })
          : m.home_resume_play({ title: resume.title })}
        icon={at === 'playing' ? 'pause' : 'play'}
        onclick={() => void play(resume)}
      />
    </div>
  {:else}
    <p class="empty">{m.home_resume_empty()}</p>
  {/if}
</Tile>

<style>
  .percent {
    color: var(--text-2);
    font-size: var(--font-size-sm);
    font-weight: 600;
  }

  .row {
    display: flex;
    align-items: flex-end;
    gap: 20px;
    margin-top: auto;
  }

  .art {
    flex: none;
    width: 132px;
  }

  .art :global(.cover) {
    border-radius: var(--radius-2xl);
    box-shadow: var(--shadow-cover);
  }

  .text {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }

  /* A long title takes three lines at most; its whole text is in the tooltip. */
  h3 {
    display: -webkit-box;
    margin: 0;
    overflow: hidden;
    font-size: var(--font-size-h3);
    line-height: 1.1;
    overflow-wrap: anywhere;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 3;
    line-clamp: 3;
  }

  h3 a:hover {
    text-decoration: underline;
  }

  p {
    margin: 0;
    overflow: hidden;
    color: var(--text-2);
    font-size: var(--font-size-md);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .track {
    color: var(--text-3);
  }

  .bar {
    height: 4px;
    margin-top: 6px;
    overflow: hidden;
    border-radius: 2px;
    background: var(--white-18);
  }

  .bar div {
    height: 100%;
    border-radius: 2px;
    background: var(--accent);
  }

  .empty {
    color: var(--text-muted);
    font-size: var(--font-size-base);
    white-space: normal;
  }

  /* The tile is narrower than 400 px, its padding included. */
  @container tile (max-width: 350px) {
    .art {
      width: 96px;
    }
  }
</style>
