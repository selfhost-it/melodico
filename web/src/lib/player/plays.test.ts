import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { AudioEngine, type Track } from './engine.svelte';
import { FakeAudio } from './fake-audio';
import { COUNT_AFTER_MS, PlayCounter, RETRY_MS, type Play } from './plays';

const song: Track = { id: 7, duration_ms: 200_000 };
const suite: Track = { id: 8, duration_ms: 900_000 };
const NOW = 1_700_000_000_000;

let audios: FakeAudio[];
let posted: Play[];
/** The answers to `POST /api/plays`, in order: a status, or 0 for no network. */
let answers: number[];
let counter: PlayCounter;
/** The plays the server took, as `onsent` tells them. */
let taken: number;
/** While set, each POST waits for it before its answer: a slow server. */
let gate: Promise<void> | null;

/** An engine on simulated audio elements that counts its plays. */
function player(): AudioEngine {
  const fetch = async (input: RequestInfo | URL, init?: RequestInit) => {
    if (init?.method === 'HEAD')
      return new Response(null, { headers: { 'X-Melodico-Stream': 'original' } });
    await gate;
    const status = answers.shift() ?? 204;
    if (status === 0) throw new TypeError('offline');
    // What the server took or refused; a server error took nothing.
    if (status < 500) posted.push(JSON.parse(String(init?.body)));
    return new Response(null, { status });
  };
  const onsent = () => void taken++;
  const plays = (counter = new PlayCounter({ fetch, now: () => NOW, onsent }));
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
    plays
  });
}

/** Plays the current element from `from` to `to` seconds, a quarter of a second at a time. */
function listen(from: number, to: number): void {
  for (let at = from; at <= to; at += 0.25) audios[0].at(at);
}

/** Lets the requests that were started end. */
const settle = () => vi.advanceTimersByTimeAsync(0);

beforeEach(() => {
  vi.useFakeTimers();
  audios = [];
  posted = [];
  answers = [];
  taken = 0;
  gate = null;
});

afterEach(() => {
  vi.useRealTimers();
});

describe('the rule of a play', () => {
  it('counts once across loading, buffering, pause and sign-out without further progress', async () => {
    const engine = player();
    engine.play(song);
    await vi.advanceTimersByTimeAsync(100_000);
    audios[0].emit('playing');
    listen(0, 99.75);
    audios[0].emit('waiting');
    await vi.advanceTimersByTimeAsync(100_000);
    expect(posted).toEqual([]);
    audios[0].emit('playing');
    audios[0].at(100);
    engine.pause();
    counter.finish();
    engine.resume();
    audios[0].emit('playing');
    engine.stop();
    counter.finish();
    await counter.settled();
    expect(posted).toEqual([{ track_id: 7, played_at: NOW / 1000, listened_ms: 100_000 }]);
  });

  it('counts at half of the track, once, with the time listened', async () => {
    const engine = player();
    engine.play(song);
    listen(0, 99.5);
    await settle();
    expect(posted).toEqual([]);
    listen(99.75, 200);
    await settle();
    expect(posted).toEqual([{ track_id: 7, played_at: NOW / 1000, listened_ms: 100_000 }]);
  });

  it('counts after 4 minutes of a long track', async () => {
    const engine = player();
    engine.play(suite);
    listen(0, COUNT_AFTER_MS / 1000);
    await settle();
    expect(posted.map((p) => p.listened_ms)).toEqual([COUNT_AFTER_MS]);
  });

  it('counts a track of unknown duration after 4 minutes', async () => {
    const engine = player();
    engine.play({ id: 9, duration_ms: 0 });
    listen(0, 10);
    await settle();
    expect(posted).toEqual([]);
    listen(10.25, COUNT_AFTER_MS / 1000);
    await settle();
    expect(posted.map((p) => p.listened_ms)).toEqual([COUNT_AFTER_MS]);
  });

  it('does not count a seek forward as listened', async () => {
    const engine = player();
    engine.play(song);
    listen(0, 50);
    engine.seek(150);
    await settle();
    listen(150, 199);
    await settle();
    expect(posted).toEqual([]);
  });

  it('counts a seek back only once listened again', async () => {
    const engine = player();
    engine.play(song);
    listen(0, 80);
    engine.seek(10);
    await settle();
    listen(10, 29.75);
    await settle();
    expect(posted).toEqual([]);
    listen(30, 40);
    await settle();
    expect(posted.map((p) => p.listened_ms)).toEqual([100_000]);
  });

  it('adds nothing while paused', async () => {
    const engine = player();
    engine.play(song);
    listen(0, 60);
    engine.pause();
    vi.advanceTimersByTime(10 * 60_000);
    await settle();
    engine.resume();
    listen(60.25, 99.75);
    await settle();
    expect(posted).toEqual([]);
    listen(100, 100);
    await settle();
    expect(posted).toHaveLength(1);
  });

  it('counts the same track again when it plays again', async () => {
    const engine = player();
    engine.play(song);
    listen(0, 200);
    engine.play(song);
    listen(0, 120);
    await settle();
    // The first play counted, then its whole listening as the second began, then the second.
    expect(posted.map((p) => [p.track_id, p.listened_ms])).toEqual([
      [7, 100_000],
      [7, 200_000],
      [7, 100_000]
    ]);
  });
});

describe('the time listened after the count', () => {
  it('goes to the server with the next play, as the same play', async () => {
    const engine = player();
    engine.play(song);
    listen(0, 200);
    engine.play(suite);
    await settle();
    expect(posted).toEqual([
      { track_id: 7, played_at: NOW / 1000, listened_ms: 100_000 },
      { track_id: 7, played_at: NOW / 1000, listened_ms: 200_000 }
    ]);
  });

  it('goes at each finish that has more of it, and never before the play counts', async () => {
    const engine = player();
    engine.play(song);
    listen(0, 60);
    counter.finish();
    await settle();
    expect(posted).toEqual([]);
    listen(60.25, 150);
    counter.finish();
    counter.finish();
    await settle();
    expect(posted.map((p) => p.listened_ms)).toEqual([100_000, 150_000]);
  });

  it('is at most the length of the track, as the server takes it', async () => {
    const engine = player();
    engine.play(song);
    listen(0, 200);
    listen(0, 60);
    counter.finish();
    await settle();
    expect(posted.map((p) => p.listened_ms)).toEqual([100_000, 200_000]);
  });
});

describe('sending', () => {
  it('sends a play again after a failure of the network or the server', async () => {
    answers = [0, 503];
    const engine = player();
    engine.play(song);
    listen(0, 100);
    await settle();
    expect(posted).toEqual([]);
    await vi.advanceTimersByTimeAsync(RETRY_MS);
    expect(posted).toEqual([]);
    await vi.advanceTimersByTimeAsync(RETRY_MS);
    expect(posted.map((p) => p.track_id)).toEqual([7]);
  });

  it('keeps the plays in order while one waits, and drops one the server refuses', async () => {
    answers = [0, 422];
    const engine = player();
    engine.play(song);
    listen(0, 100);
    await settle();
    engine.play(suite);
    listen(0, 240);
    await settle();
    expect(posted).toEqual([]);
    await vi.advanceTimersByTimeAsync(RETRY_MS);
    expect(posted.map((p) => p.track_id)).toEqual([7, 8]);
    await vi.advanceTimersByTimeAsync(RETRY_MS);
    expect(posted).toHaveLength(2);
    // Only the play the server took tells the lists of plays.
    expect(taken).toBe(1);
  });

  it('settles once the plays sent so far have their answer, as the sign-out waits for', async () => {
    let open = () => {};
    gate = new Promise((resolve) => (open = resolve));
    const engine = player();
    engine.play(song);
    listen(0, 150);
    // A play sent while the one before waits for its answer.
    counter.finish();
    let done = false;
    const settled = counter.settled().then(() => (done = true));
    await settle();
    expect(done).toBe(false);
    open();
    await settled;
    expect(posted.map((p) => p.listened_ms)).toEqual([100_000, 150_000]);
  });

  it('sends at once a play waiting to go again, and settles once it has its answer', async () => {
    answers = [0];
    const engine = player();
    engine.play(song);
    listen(0, 100);
    await settle();
    expect(posted).toEqual([]);
    await counter.settled();
    expect(posted.map((p) => p.listened_ms)).toEqual([100_000]);
    await vi.advanceTimersByTimeAsync(RETRY_MS * 2);
    expect(posted).toHaveLength(1);
  });

  it('settles when the play waiting fails again, and dispose drops its retry', async () => {
    answers = [0, 0];
    const engine = player();
    engine.play(song);
    listen(0, 100);
    await settle();
    await counter.settled();
    counter.dispose();
    await vi.advanceTimersByTimeAsync(RETRY_MS * 2);
    expect(posted).toEqual([]);
  });

  it('drops the plays waiting once disposed, at sign-out', async () => {
    answers = [0];
    const engine = player();
    engine.play(song);
    listen(0, 100);
    await settle();
    counter.dispose();
    await vi.advanceTimersByTimeAsync(RETRY_MS * 2);
    expect(posted).toEqual([]);
  });
});
