import { beforeEach, describe, expect, it } from 'vitest';
import { toasts } from '../components/toast.svelte';
import { m } from '../paraglide/messages';
import { AudioEngine, VOLUME_KEY, type EngineOptions, type Track } from './engine.svelte';
import { FakeAudio } from './fake-audio';

const first: Track = { id: 7, duration_ms: 200_000 };
const second: Track = { id: 8, duration_ms: 90_000 };

let audios: FakeAudio[];
let advanced: (Track | null)[];
let stored: Map<string, string>;
/** `X-Melodico-Stream` the simulated server answers to HEAD; null: the request fails. */
let kind: string | null;
let heads: string[];

/** Lets the HEAD request and what follows it end. */
const settle = () => new Promise((resolve) => setTimeout(resolve));

/** A HEAD request that answers `mp3_320` only when the test calls `answer`. */
function slowHead(): { fetch: typeof fetch; answer: () => void } {
  const head = { answer: () => {} };
  const fetch = () =>
    new Promise<Response>((resolve) => {
      head.answer = () =>
        resolve(new Response(null, { headers: { 'X-Melodico-Stream': 'mp3_320' } }));
    });
  return { fetch, answer: () => head.answer() };
}

/** An engine on simulated audio elements: audios[0] is the first current one, audios[1] the spare. */
function engine(options: EngineOptions = {}, opus?: string[]): AudioEngine {
  return new AudioEngine({
    create: () => {
      const audio = new FakeAudio(opus);
      audios.push(audio);
      return audio as unknown as HTMLAudioElement;
    },
    storage: {
      getItem: (key) => stored.get(key) ?? null,
      setItem: (key, value) => void stored.set(key, value)
    },
    onadvance: (track) => advanced.push(track),
    fetch: async (input, init) => {
      heads.push(`${init?.method} ${input}`);
      if (kind === null) throw new TypeError('offline');
      return new Response(null, { headers: { 'X-Melodico-Stream': kind } });
    },
    ...options
  });
}

beforeEach(() => {
  audios = [];
  advanced = [];
  stored = new Map();
  kind = 'original';
  heads = [];
  toasts.splice(0);
});

describe('the stream', () => {
  it('asks for the quality auto and the Opus the browser plays', () => {
    for (const [opus, query] of [
      [['ogg', 'webm'], 'opus=ogg'],
      [['webm'], 'opus=webm&unplayable=opus'],
      [[], 'opus=none&unplayable=opus']
    ] as const) {
      audios = [];
      engine({}, [...opus]).play(first);
      expect(audios[0].src).toBe(`/api/tracks/7/stream?quality=auto&${query}`);
    }
  });
});

describe('playback', () => {
  it('goes from loading to playing, with the duration of the metadata', () => {
    const player = engine();
    player.play(first);
    expect(player.state).toBe('loading');
    expect(audios[0].plays).toBe(1);
    audios[0].emit('playing');
    expect(player.state).toBe('playing');
    expect(player.track).toBe(first);
    expect(player.duration).toBe(200);
  });

  it('pauses, buffers and resumes', () => {
    const player = engine();
    player.play(first);
    audios[0].emit('playing');
    audios[0].emit('waiting');
    expect(player.state).toBe('buffering');
    audios[0].emit('playing');
    player.pause();
    expect([player.state, audios[0].paused]).toEqual(['paused', true]);
    player.resume();
    expect(audios[0].paused).toBe(false);
    audios[0].emit('playing');
    expect(player.state).toBe('playing');
  });

  it('starts and stops the spare element in the first gesture, for Safari', () => {
    const player = engine();
    player.play(first);
    expect([audios[1].plays, audios[1].paused, audios[1].src]).toEqual([1, true, '']);
    player.play(second);
    player.resume();
    expect(audios[1].plays).toBe(1);
  });

  it('pauses when the browser pauses by itself', () => {
    const player = engine();
    player.play(first);
    audios[0].emit('playing');
    audios[0].emit('pause');
    expect(player.state).toBe('paused');
  });

  it('stays paused when the browser refuses to start', async () => {
    const player = engine();
    audios[0].playResult = () => Promise.reject(new DOMException('', 'NotAllowedError'));
    player.play(first);
    await Promise.resolve();
    expect(player.state).toBe('paused');
  });

  it('gives the position in quarter seconds', () => {
    const player = engine();
    player.play(first);
    audios[0].at(12.34);
    expect(player.position).toBe(12.25);
  });

  it('seeks the original file in the element', async () => {
    const player = engine();
    player.play(first);
    player.seek(61.5);
    await settle();
    expect([audios[0].currentTime, player.position]).toEqual([61.5, 61.5]);
    expect(audios[0].src).toBe('/api/tracks/7/stream?quality=auto&opus=ogg');
    expect(heads).toEqual(['HEAD /api/tracks/7/stream?quality=auto&opus=ogg']);
    player.seek(500);
    expect(player.position).toBe(200);
  });

  it('seeks once the metadata came, for the source it was asked for', async () => {
    const player = engine();
    player.play(first);
    audios[0].readyState = 0;
    player.seek(30);
    await settle();
    expect(audios[0].currentTime).toBe(0);
    audios[0].emit('loadedmetadata');
    expect(audios[0].currentTime).toBe(30);
    player.seek(40);
    await settle();
    player.play(second);
    audios[0].emit('loadedmetadata');
    expect(audios[0].currentTime).toBe(0);
  });
});

describe('seek on a transcode', () => {
  it('opens the stream again at the offset, once asked what it is', async () => {
    kind = 'mp3_320';
    const player = engine();
    player.play(first);
    audios[0].emit('playing');
    player.seek(61.5);
    expect(player.position).toBe(61.5);
    await settle();
    expect(audios[0].src).toBe('/api/tracks/7/stream?quality=auto&opus=ogg&offset=61.500');
    expect([audios[0].currentTime, audios[0].plays, player.state]).toEqual([0, 2, 'loading']);
    audios[0].at(2.1);
    expect(player.position).toBe(63.5);
    player.seek(10);
    await settle();
    expect(audios[0].src).toBe('/api/tracks/7/stream?quality=auto&opus=ogg&offset=10.000');
    expect(heads).toHaveLength(1);
  });

  it('stays paused when it was', async () => {
    kind = 'opus_128';
    const player = engine();
    player.play(first);
    audios[0].emit('playing');
    player.pause();
    player.seek(30);
    await settle();
    expect(audios[0].src).toContain('offset=30.000');
    expect([audios[0].plays, player.state, player.position]).toEqual([1, 'paused', 30]);
  });

  it('keeps a pause that comes while the server answers', async () => {
    const head = slowHead();
    const player = engine({ fetch: head.fetch });
    player.play(first);
    audios[0].emit('playing');
    player.seek(30);
    player.pause();
    head.answer();
    await settle();
    expect(audios[0].src).toContain('offset=30.000');
    expect([audios[0].plays, audios[0].paused, player.state]).toEqual([1, true, 'paused']);
  });

  it('without an answer to HEAD, takes a stream of unknown length for a transcode', async () => {
    kind = null;
    const player = engine();
    player.play(first);
    audios[0].duration = Infinity;
    player.seek(30);
    await settle();
    expect(audios[0].src).toContain('offset=30.000');
    audios[0].duration = 200;
    player.seek(40);
    await settle();
    expect(audios[0].currentTime).toBe(40);
    expect(heads).toHaveLength(2);
  });

  it('asks again for the next track', async () => {
    kind = 'mp3_128';
    const player = engine();
    player.play(first);
    player.seek(5);
    await settle();
    player.next = second;
    player.skip();
    player.seek(5);
    await settle();
    expect(heads).toEqual([
      'HEAD /api/tracks/7/stream?quality=auto&opus=ogg',
      'HEAD /api/tracks/8/stream?quality=auto&opus=ogg'
    ]);
  });
});

describe('the next track', () => {
  it('loads 15 s before the end and plays on ended, in the other element', () => {
    const player = engine();
    player.play(first);
    player.next = second;
    audios[0].at(184);
    expect(audios[1].src).toBe('');
    audios[0].at(185.5);
    expect(audios[1].src).toBe('/api/tracks/8/stream?quality=auto&opus=ogg');
    expect(audios[1].paused).toBe(true);
    audios[0].ended = true;
    audios[0].emit('ended');
    expect(audios[1].paused).toBe(false);
    expect([player.track, player.duration, player.position, player.next]).toEqual([
      second,
      90,
      0,
      null
    ]);
    expect(advanced).toEqual([second]);
    expect(audios[0].src).toBe('');
    // The old element is the spare now: its events no longer move the state.
    audios[0].emit('playing');
    expect(player.state).toBe('loading');
    audios[1].emit('playing');
    expect(player.state).toBe('playing');
  });

  it('loads at once a next track that was not preloaded', () => {
    const player = engine();
    player.play(first);
    player.next = second;
    player.skip();
    expect(audios[0].src).toBe('/api/tracks/8/stream?quality=auto&opus=ogg');
    expect(player.track).toBe(second);
  });

  it('leaves the engine idle at the end without a next track', () => {
    const player = engine();
    player.play(first);
    audios[0].emit('playing');
    audios[0].emit('ended');
    expect(player.state).toBe('idle');
    expect(advanced).toEqual([null]);
  });
});

describe('errors', () => {
  it('tries again once after a network error, at the same position', async () => {
    const player = engine();
    player.play(first);
    player.next = second;
    audios[0].emit('playing');
    audios[0].at(30);
    audios[0].fail(2);
    await settle();
    expect(audios[0].src).toBe('/api/tracks/7/stream?quality=auto&opus=ogg#t=30.000');
    expect([player.position, player.state, player.track]).toEqual([30, 'loading', first]);
    expect(toasts).toEqual([]);
    audios[0].fail(2);
    expect(toasts.map((t) => t.message)).toEqual([m.player_unplayable()]);
    expect(player.track).toBe(second);
    expect(advanced).toEqual([second]);
  });

  it('tries a transcode again at the offset', async () => {
    kind = 'mp3_320';
    const player = engine();
    player.play(first);
    audios[0].emit('playing');
    audios[0].at(30);
    audios[0].fail(2);
    await settle();
    expect(audios[0].src).toBe('/api/tracks/7/stream?quality=auto&opus=ogg&offset=30.000');
    expect([audios[0].currentTime, player.state]).toEqual([0, 'loading']);
  });

  it('keeps a pause that comes before the second attempt', async () => {
    const head = slowHead();
    const player = engine({ fetch: head.fetch });
    player.play(first);
    audios[0].emit('playing');
    audios[0].at(30);
    audios[0].fail(2);
    player.pause();
    head.answer();
    await settle();
    expect(audios[0].src).toContain('offset=30.000');
    expect([audios[0].plays, audios[0].paused, player.state]).toEqual([1, true, 'paused']);
  });

  it('a network error after the track played again has its own second attempt', () => {
    const player = engine();
    player.play(first);
    audios[0].fail(2);
    audios[0].emit('playing');
    audios[0].fail(2);
    expect(toasts).toEqual([]);
  });

  it('a track the browser cannot decode moves on at once', () => {
    const player = engine();
    player.play(first);
    player.next = second;
    audios[0].fail(4);
    expect(toasts).toHaveLength(1);
    expect(player.track).toBe(second);
  });

  it('without a next track the error stays', () => {
    const player = engine();
    player.play(first);
    audios[0].fail(3);
    expect(player.state).toBe('error');
  });

  it('a failed preload loads the track again when it is its turn', () => {
    const player = engine();
    player.play(first);
    player.next = second;
    audios[0].at(190);
    audios[1].fail(2);
    expect(toasts).toEqual([]);
    audios[0].emit('ended');
    expect(audios[0].src).toBe('/api/tracks/8/stream?quality=auto&opus=ogg');
    expect(audios[1].src).toBe('');
  });
});

describe('the volume', () => {
  it('is kept in the browser and applies to both elements', () => {
    const player = engine();
    expect(player.volume).toBe(1);
    player.setVolume(0.4);
    expect(audios.map((a) => a.volume)).toEqual([0.4, 0.4]);
    expect(stored.get(VOLUME_KEY)).toBe('0.4');
    player.setVolume(3);
    expect(player.volume).toBe(1);
    stored.set(VOLUME_KEY, '0.25');
    expect(engine().volume).toBe(0.25);
    stored.set(VOLUME_KEY, 'loud');
    expect(engine().volume).toBe(1);
  });

  it('mutes both elements and keeps the volume for when it ends', () => {
    const player = engine();
    player.setVolume(0.6);
    player.setMuted(true);
    expect(audios.map((a) => a.volume)).toEqual([0, 0]);
    expect(player.volume).toBe(0.6);
    player.setMuted(false);
    expect(audios.map((a) => a.volume)).toEqual([0.6, 0.6]);
    // A new volume turns the sound on again.
    player.setMuted(true);
    player.setVolume(0.7);
    expect(player.muted).toBe(false);
    expect(audios.map((a) => a.volume)).toEqual([0.7, 0.7]);
  });
});
