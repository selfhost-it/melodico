import { Player } from '../src/lib/player/player.svelte';

let started = 0;
let startupMs: number | undefined;
const player = new Player({
  context: () => new AudioContext({ sampleRate: 48_000, latencyHint: 'playback' }),
  playback: () => ({ gain: 'off', gapless: true, crossfade: 0 }),
  onchange(engine) {
    if (engine.state === 'playing') startupMs ??= performance.now() - started;
  }
});
const engine = player.engine;

export function start(seconds: number, next = seconds) {
  startupMs = undefined;
  started = performance.now();
  player.play(
    [7, 8].map((id) => ({ id, title: String(id), duration_ms: (id === 7 ? seconds : next) * 1000 }))
  );
}

export function seek(remaining: number) {
  player.seek(engine.duration - remaining);
}

// Return only scalars so the probe cannot retain PCM across samples.
export function snapshot() {
  const decoded = engine['decoded'];
  const current = decoded.current?.audio;
  const next = engine['seams'].scheduled?.voice.audio;
  let pcm = 0;
  const buffers = new Set([current?.['buffer'], next?.['buffer']]);
  for (const b of buffers) if (b) pcm += b.length * b.numberOfChannels * 4;
  return {
    id: engine.track?.id,
    state: engine.state,
    position: engine.position,
    mode: engine.mode,
    scheduled: !!next,
    start: current?.start,
    length: current?.length,
    seam: engine.seam,
    cacheIds: [7, 8].filter((id) => decoded.has({ id, duration_ms: engine.duration * 1000 })),
    pcm,
    startupMs
  };
}

export function clear() {
  player.clear();
}

export function replay() {
  startupMs = undefined;
  started = performance.now();
  player.resume();
}
