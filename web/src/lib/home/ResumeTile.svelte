<script lang="ts">
  import { resolve } from '$app/paths';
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
   * "Riprendi" (without audiobooks): the album of the saved queue, "Album · 27%",
   * with a ring of that share around its cover. The button goes on where the player stopped, which
   * holds the saved queue, else plays the album from that track.
   * The audiobook comes with the audiobooks.
   */
  let { resume }: { resume?: Resume | null } = $props();
  const ring = 2 * Math.PI * 25;

  async function play(album: Resume) {
    const player = appPlayer();
    if (player.engine.track?.id === album.track_id) return player.resume();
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

<Tile label={m.home_resume()} span={5}>
  {#if resume}
    <div class="row">
      <div class="disc">
        <svg width="60" height="60" viewBox="0 0 60 60" aria-hidden="true">
          <circle cx="30" cy="30" r="25" class="track" />
          <circle
            cx="30"
            cy="30"
            r="25"
            class="done"
            stroke-dasharray="{(ring * resume.percent) / 100} {ring}"
          />
        </svg>
        <span class="cover">
          <Cover src={albumCover(resume.id, resume.cover_hash, 256)} seed={resume.title} />
        </span>
      </div>
      <div class="text">
        <p class="kind">{m.home_resume_album({ percent: resume.percent })}</p>
        <h3>
          <a href={resolve('/(app)/albums/[id]', { id: String(resume.id) })}>{resume.title}</a>
        </h3>
        <p class="sub">
          {[
            artistName(resume.artist),
            m.home_resume_track({ number: resume.track_number, count: resume.track_count })
          ]
            .filter(Boolean)
            .join(' · ')}
        </p>
      </div>
      <RoundPlay
        label={m.home_resume_play({ title: resume.title })}
        size={44}
        onclick={() => void play(resume)}
      />
    </div>
  {:else}
    <p class="empty">{m.home_resume_empty()}</p>
  {/if}
</Tile>

<style>
  .row {
    display: flex;
    align-items: center;
    gap: 14px;
  }

  .disc {
    position: relative;
    flex: 0 0 60px;
    height: 60px;
  }

  .track,
  .done {
    fill: none;
    stroke-width: 4;
  }

  .track {
    stroke: var(--white-12);
  }

  .done {
    stroke: var(--accent);
    stroke-linecap: round;
    transform: rotate(-90deg);
    transform-origin: center;
  }

  .cover {
    position: absolute;
    inset: 9px;
    overflow: hidden;
    border-radius: 50%;
  }

  .cover :global(.cover) {
    border-radius: 0;
    box-shadow: none;
  }

  .text {
    flex: 1;
    min-width: 0;
  }

  .kind {
    margin: 0;
    color: var(--text-muted);
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: 0.1em;
    text-transform: uppercase;
  }

  h3 {
    margin: 2px 0 0;
    overflow: hidden;
    font-family: var(--font-ui);
    font-size: var(--font-size-lg);
    font-weight: 600;
    letter-spacing: normal;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  h3 a:hover {
    text-decoration: underline;
  }

  .sub,
  .empty {
    margin: 1px 0 0;
    overflow: hidden;
    color: var(--text-muted);
    font-size: var(--font-size-sm);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .empty {
    white-space: normal;
    font-size: var(--font-size-base);
  }
</style>
