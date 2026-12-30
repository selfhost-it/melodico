import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { AudioEngine, type Track } from './engine.svelte';
import { FakeAudio } from './fake-audio';
import { NowPlayingReporter, REPORT_EVERY_MS } from './now-playing';

const first: Track = { id: 7, duration_ms: 200_000 };
const second: Track = { id: 8, duration_ms: 90_000 };

let audios: FakeAudio[];
/** The bodies of `PUT /api/me/now-playing`, as `state track position`, as they go out. */
let sent: string[];
/** While set, each PUT waits for it before its answer: a slow server. */
let gate: Promise<void> | null;
/** The reporter of the last `player()`. */
let reporter: NowPlayingReporter;

function player(): AudioEngine {
  const fetch = async (input: RequestInfo | URL, init?: RequestInit) => {
    if (init?.method === 'PUT') {
      const body = JSON.parse(String(init.body));
      sent.push(`${body.state} ${body.track_id} ${body.position_ms}`);
      await gate;
    }
    return new Response(null, { status: 204, headers: { 'X-Melodico-Stream': 'original' } });
  };
  reporter = new NowPlayingReporter({ fetch });
  return new AudioEngine({
    create: () => {
      const audio = new FakeAudio();
      // Its data keep coming: the engine opens a silent stream again.
      setInterval(() => audio.emit('progress'), 1000);
      audios.push(audio);
      return audio as unknown as HTMLAudioElement;
    },
    storage: { getItem: () => null, setItem: () => {} },
    fetch,
    onchange: (engine) => reporter.changed(engine)
  });
}

beforeEach(() => {
  vi.useFakeTimers();
  audios = [];
  sent = [];
  gate = null;
});

/** Lets the updates waiting go out. */
const settle = () => vi.advanceTimersByTimeAsync(0);

afterEach(() => {
  vi.useRealTimers();
});

describe('now playing', () => {
  it('tells each change of state or track, not the steps of loading', async () => {
    const engine = player();
    await settle();
    expect(sent).toEqual([]);
    engine.play(first);
    await settle();
    audios[0].emit('playing');
    audios[0].at(20);
    await settle();
    engine.pause();
    await settle();
    engine.resume();
    audios[0].emit('playing');
    await settle();
    engine.next = second;
    audios[0].emit('ended');
    await settle();
    engine.skip();
    await settle();
    expect(sent).toEqual([
      'playing 7 0',
      'paused 7 20000',
      'playing 7 20000',
      'playing 8 0',
      'stopped null 0'
    ]);
  });

  it('tells only where a change ended, not the steps on the way', async () => {
    const engine = player();
    engine.play(first);
    audios[0].emit('playing');
    await settle();
    engine.pause();
    await settle();
    // The new track shows while the engine is still paused, then it loads.
    engine.play(second);
    await settle();
    expect(sent).toEqual(['playing 7 0', 'paused 7 0', 'playing 8 0']);
  });

  it('sends an update only once the one before has its answer', async () => {
    let open = () => {};
    gate = new Promise((resolve) => (open = resolve));
    const engine = player();
    engine.play(first);
    await settle();
    engine.pause();
    await settle();
    expect(sent).toEqual(['playing 7 0']);
    open();
    await settle();
    expect(sent).toEqual(['playing 7 0', 'paused 7 0']);
  });

  it('tells it again every 30 seconds while a track plays or waits paused', async () => {
    const engine = player();
    engine.play(first);
    await settle();
    audios[0].emit('playing');
    audios[0].at(30);
    await settle();
    await vi.advanceTimersByTimeAsync(REPORT_EVERY_MS);
    engine.pause();
    await settle();
    await vi.advanceTimersByTimeAsync(REPORT_EVERY_MS * 2);
    engine.skip();
    await settle();
    await vi.advanceTimersByTimeAsync(REPORT_EVERY_MS * 2);
    expect(sent).toEqual([
      'playing 7 0',
      'playing 7 30000',
      'paused 7 30000',
      'paused 7 30000',
      'paused 7 30000',
      'stopped null 0'
    ]);
  });

  it('settles once the stop has its answer, as the sign-out waits for', async () => {
    const engine = player();
    engine.play(first);
    await settle();
    let open = () => {};
    gate = new Promise((resolve) => (open = resolve));
    engine.stop();
    let done = false;
    const settled = reporter.settled().then(() => (done = true));
    await settle();
    expect(sent).toEqual(['playing 7 0', 'stopped null 0']);
    expect(done).toBe(false);
    open();
    await settled;
    expect(done).toBe(true);
  });
});

it('reports actual starts even for queue entries without an album id', async () => {
  const starts: string[] = [];
  const reporter = new NowPlayingReporter({
    fetch: async (url, init) => {
      if (init?.method === 'POST') starts.push(String(url));
      return new Response(null, { status: 204 });
    }
  });
  const change = async (state: import('./engine-types').PlayerState, track = first) => {
    reporter.changed({ state, track, position: 0 });
    await settle();
  };
  await change('paused');
  await change('loading');
  await change('buffering');
  expect(starts).toEqual([]);
  await change('playing');
  await change('buffering');
  await change('playing');
  await change('loading', second);
  expect(starts).toEqual(['/api/tracks/7/started']);
  await change('playing', second);
  expect(starts).toEqual(['/api/tracks/7/started', '/api/tracks/8/started']);
  await change('idle');
});
