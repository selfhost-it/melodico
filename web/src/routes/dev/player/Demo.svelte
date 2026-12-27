<script lang="ts">
  import { measure } from './silence';
  import { onDestroy } from 'svelte';
  import { page } from '$app/state';
  import type { components } from '../../../lib/api/schema';
  import Toaster from '../../../lib/components/Toaster.svelte';
  import { NowPlayingReporter } from '../../../lib/player/now-playing';
  import { connectMediaSession } from '../../../lib/player/media-session.svelte';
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
  const params = page.url.searchParams;
  const gain = params.get('gain');
  const player = new Player({
    playback: () => ({
      gain: gain === 'album' || gain === 'track' ? gain : 'off',
      gapless: params.get('gapless') === '1',
      crossfade: Number(params.get('fade'))
    }),
    plays: new PlayCounter(),
    onchange: (engine) => nowPlaying.changed(engine)
  });
  const engine = player.engine;
  let silence = $state('—');
  let measuring = false;
  function play(i: number) {
    player.play(tracks, i);
    if (engine.output && !measuring && params.has('gapless')) {
      measuring = true;
      void measure(engine.output, (ms) => (silence = ms.toFixed(3))).catch(
        () => (silence = 'unavailable')
      );
    }
  }
  onDestroy(() => {
    engine.stop();
    engine.dispose();
  });

  if (params.has('session')) $effect(() => connectMediaSession(player));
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
        <button type="button" class="btn btn-secondary" onclick={() => play(i)}>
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
    <button
      type="button"
      class="btn btn-secondary"
      onclick={() => player.seek(engine.duration - 5)}
    >
      Seek near the end
    </button>
    <button type="button" class="btn btn-secondary" onclick={() => player.next()}>Next</button>
    <button
      type="button"
      class="btn btn-secondary"
      onclick={() => player.setShuffle(!player.queue.shuffle)}
    >
      Shuffle
    </button>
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
    <dt>Mode</dt>
    <dd data-testid="mode">{engine.mode}</dd>
    <dt>Seam (ms)</dt>
    <dd data-testid="seam">{engine.seam?.toFixed(1) ?? '—'}</dd>
    <dt>Silence (ms)</dt>
    <dd data-testid="silence">{silence}</dd>
    <dt>Gain</dt>
    <dd data-testid="gain">{engine.gain.toFixed(3)}</dd>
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
