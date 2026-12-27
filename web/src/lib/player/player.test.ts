import { beforeEach, describe, expect, it, vi } from 'vitest';
import { toasts } from '../components/toast.svelte';
import { AudioEngine } from './engine.svelte';
import { FakeAudio } from './fake-audio';
import { Player } from './player.svelte';
import type { QueueTrack } from './queue.svelte';

const track = (id: number, disabled = false): QueueTrack => ({
  id,
  duration_ms: 100_000,
  title: `T${id}`,
  disabled
});

let audios: FakeAudio[];
/** `X-Melodico-Stream` the simulated server answers to HEAD. */
let kind: string;
let heads: number;
let changes: number;

const create = () => {
  const audio = new FakeAudio();
  audios.push(audio);
  return audio as unknown as HTMLAudioElement;
};
const fetch = async () => {
  heads++;
  return new Response(null, { headers: { 'X-Melodico-Stream': kind } });
};
const storage = { getItem: () => null, setItem: () => {} };
const settle = () => new Promise((resolve) => setTimeout(resolve));

/** A player on simulated audio elements: audios[0] is the first current one, audios[1] the spare. */
function player(): Player {
  const p = new Player({ create, fetch, storage, random: () => 0 });
  p.onchange = () => changes++;
  return p;
}

beforeEach(() => {
  audios = [];
  kind = 'original';
  heads = 0;
  changes = 0;
  toasts.splice(0);
});

describe('the queue drives the engine', () => {
  it('plays a list, preloads the next track and follows the engine at the end of a track', () => {
    const p = player();
    p.play([track(1), track(2), track(3)], 1);
    expect(p.engine.track?.id).toBe(2);
    expect(p.engine.next?.id).toBe(3);
    audios[0].emit('ended');
    expect(p.queue.current?.id).toBe(3);
    expect(p.engine.track?.id).toBe(3);
    expect(p.engine.next).toBeNull();
    expect(changes).toBe(2);
  });

  it('gives the engine the new next track after each change', () => {
    const p = player();
    p.play([track(1), track(2), track(3)]);
    p.playNext([track(9)]);
    expect(p.engine.next?.id).toBe(9);
    p.setRepeat('one');
    expect(p.engine.next?.id).toBe(1);
    p.setRepeat('off');
    // The draw 0 puts [9, 2, 3] after the current track as [2, 3, 9].
    p.setShuffle(true);
    expect(p.engine.next?.id).toBe(2);
    p.move(1, 3);
    expect(p.engine.next?.id).toBe(3);
  });

  it('a track disabled on another device leaves the preload, without a save', () => {
    const p = player();
    p.play([track(1), track(2), track(3)]);
    const before = changes;
    p.setDisabled(2, true);
    expect(p.engine.next?.id).toBe(3);
    expect(changes).toBe(before);
  });

  it('next and previous play at once; at the ends nothing changes', () => {
    const p = player();
    p.play([track(1), track(2)]);
    p.previous();
    expect(p.engine.track?.id).toBe(1);
    p.next();
    p.next();
    expect(p.engine.track?.id).toBe(2);
    p.jump(0);
    expect(p.engine.track?.id).toBe(1);
  });

  it('removing the current track plays the next one, or shows it paused', () => {
    const p = player();
    p.play([track(1), track(2), track(3)]);
    audios[0].emit('playing');
    p.remove(0);
    expect(p.engine.track?.id).toBe(2);
    expect(p.engine.state).toBe('loading');
    p.engine.pause();
    p.remove(0);
    expect(p.engine.track?.id).toBe(3);
    expect(p.engine.state).toBe('paused');
    p.remove(0);
    expect(p.engine.track).toBeNull();
    expect(p.engine.state).toBe('idle');
  });

  it('a list without a playable track leaves the queue and the music as they are', () => {
    const p = player();
    expect(p.play([track(1), track(2)])).toBe(true);
    const before = changes;
    expect(p.play([track(5, true)])).toBe(false);
    expect(p.queue.tracks.map((t) => t.id)).toEqual([1, 2]);
    expect([p.engine.track?.id, p.engine.state]).toEqual([1, 'loading']);
    expect(changes).toBe(before);
  });

  it('"Shuffle" plays a list mixed, "Play" the next one in its order', () => {
    const p = player();
    // The draw 0 starts from the first track and puts the others, [2, 3], as [3, 2].
    expect(p.shuffle([track(1), track(2), track(3)])).toBe(true);
    expect([p.engine.track?.id, p.engine.next?.id]).toEqual([1, 3]);
    p.play([track(4), track(5), track(6)]);
    expect([p.engine.track?.id, p.engine.next?.id]).toEqual([4, 5]);
    const before = changes;
    expect(p.shuffle([track(7, true)])).toBe(false);
    expect([p.engine.track?.id, p.engine.next?.id, changes]).toEqual([4, 5, before]);
  });

  it('shuffle on and off changes the next track, and the one playing goes on', () => {
    const p = player();
    p.play([track(1), track(2), track(3)]);
    audios[0].emit('playing');
    audios[0].at(30);
    const { plays } = audios[0];
    p.setShuffle(true);
    expect(p.engine.next?.id).toBe(3);
    p.setShuffle(false);
    expect(p.engine.next?.id).toBe(2);
    expect([audios[0].plays, audios[0].currentTime, p.engine.state]).toEqual([
      plays,
      30,
      'playing'
    ]);
  });

  it('a failed track moves on, with repeat one too; after a round of failures it stops', async () => {
    vi.stubGlobal('addEventListener', vi.fn());
    const p = player();
    p.play([track(1), track(2), track(3)]);
    p.setRepeat('one');
    audios[0].fail(3);
    await settle();
    expect([p.queue.current?.id, p.engine.track?.id]).toEqual([2, 2]);
    p.setRepeat('all');
    audios[0].fail(3);
    await settle();
    expect(p.engine.track?.id).toBe(3);
    audios[0].fail(3);
    await settle();
    expect([p.queue.current?.id, p.engine.track?.id, p.engine.state]).toEqual([3, 3, 'error']);
    expect(toasts).toHaveLength(3);
  });

  it('clearing stops the engine', () => {
    const p = player();
    p.play([track(1), track(2)]);
    p.clear();
    expect(p.engine.state).toBe('idle');
    expect(p.engine.next).toBeNull();
    expect(audios[0].src).toBe('');
  });
});

it('Play/Pause pauses a playing track and resumes a paused one; without a track it does nothing', () => {
  const p = player();
  p.toggle();
  expect(audios[0].plays).toBe(0);
  p.play([track(1)]);
  expect(p.playing).toBe(true);
  audios[0].emit('playing');
  p.toggle();
  expect(p.engine.state).toBe('paused');
  expect(p.playing).toBe(false);
  p.toggle();
  expect(audios[0].paused).toBe(false);
  audios[0].emit('playing');
  expect(p.playing).toBe(true);
});

describe('a cued track', () => {
  const engine = () => new AudioEngine({ create, fetch, storage });

  it('shows the track paused at its position and loads nothing until resume', async () => {
    const e = engine();
    e.cue(track(5), 42);
    await settle();
    expect([e.state, e.track?.id, e.position, audios[0].src]).toEqual(['paused', 5, 42, '']);
    e.resume();
    expect(audios[0].src).toContain('/api/tracks/5/stream?');
    expect(audios[0].src).not.toContain('offset');
    // The start goes in the URL: WebKit drops a currentTime set before the metadata.
    expect(audios[0].src).toMatch(/#t=42\.000$/);
    expect(audios[0].plays).toBe(1);
  });

  it('opens a transcode at its offset, the position a seek gave while paused', async () => {
    kind = 'mp3_320';
    const e = engine();
    e.cue(track(5), 42);
    e.seek(30);
    await settle();
    expect(e.position).toBe(30);
    e.resume();
    expect(audios[0].src).toContain('offset=30.000');
    expect(heads).toBe(1);
  });

  it('at the start, asks nothing of the server', () => {
    const e = engine();
    e.cue(track(5));
    e.resume();
    expect(heads).toBe(0);
    expect(audios[0].src).toContain('/api/tracks/5/stream?');
  });

  it('gives way to a track played meanwhile', () => {
    const e = engine();
    e.cue(track(5), 42);
    e.play(track(6));
    e.pause();
    e.resume();
    expect(audios[0].src).toContain('/api/tracks/6/stream?');
  });
});

it('a saved current track disabled since gives way to the next one, from its start', () => {
  const p = player();
  p.restore([track(1), track(2, true), track(3)], 1, 30);
  expect([p.queue.current?.id, p.engine.track?.id, p.engine.position]).toEqual([3, 3, 0]);
});
