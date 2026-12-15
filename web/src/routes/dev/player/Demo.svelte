<script lang="ts">
  import { page } from '$app/state';
  import type { components } from '../../../lib/api/schema';
  import Toaster from '../../../lib/components/Toaster.svelte';
  import { NowPlayingReporter } from '../../../lib/player/now-playing';
  import { Player } from '../../../lib/player/player.svelte';
  import { PlayCounter } from '../../../lib/player/plays';
  import { connect } from '../../../lib/player/sync';

  type Track = components['schemas']['Track'];

  // The tracks of ?tracks=ID,ID,… in that order, played through the queue; with ?sync the server keeps
  // the queue. The player against a real server, for development and the Playwright tests
  // (web/tests/player.spec.ts, web/tests/queue.spec.ts).
  const ids = (page.url.searchParams.get('tracks') ?? '').split(',').map(Number);
  let tracks: Track[] = $state([]);
  const nowPlaying = new NowPlayingReporter();
  const player = new Player({
    plays: new PlayCounter(),
    onchange: (engine) => nowPlaying.changed(engine)
  });
  const engine = player.engine;

  if (page.url.searchParams.has('sync')) $effect(() => connect(player));

  $effect(() => {
    void fetch('/api/tracks?limit=500')
      .then((answer) => answer.json())
      .then((list: { items: Track[] }) => {
        tracks = ids.flatMap((id) => list.items.filter((t) => t.id === id));
      });
  });
</script>

<main lang="en">
  <h1>Player</h1>
  <ul>
    {#each tracks as track, i (track.id)}
      <li>
        <button type="button" class="btn btn-secondary" onclick={() => player.play(tracks, i)}>
          Play {track.title}
        </button>
      </li>
    {/each}
  </ul>
  <div class="controls">
    <button type="button" class="btn btn-secondary" onclick={() => player.pause()}>Pause</button>
    <button type="button" class="btn btn-secondary" onclick={() => player.resume()}>Resume</button>
    <button
      type="button"
      class="btn btn-secondary"
      onclick={() => player.seek(engine.duration / 2)}
    >
      Seek to the middle
    </button>
    <button type="button" class="btn btn-secondary" onclick={() => player.next()}>Next</button>
  </div>
  <dl>
    <dt>State</dt>
    <dd data-testid="state">{engine.state}</dd>
    <dt>Track</dt>
    <dd data-testid="track">{engine.track?.id ?? ''}</dd>
    <dt>Position</dt>
    <dd data-testid="position">{engine.position}</dd>
    <dt>Duration</dt>
    <dd data-testid="duration">{engine.duration}</dd>
    <dt>Queue</dt>
    <dd data-testid="queue">{player.queue.tracks.map((t) => t.id).join(',')}</dd>
  </dl>
</main>
<Toaster dismissLabel="Close" />

<style>
  main {
    padding: 40px;
  }

  .controls {
    display: flex;
    gap: var(--space-2);
  }
</style>
