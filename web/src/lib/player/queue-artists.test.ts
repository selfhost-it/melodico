import { describe, expect, it } from 'vitest';
import { Queue, type QueueTrack } from './queue.svelte';

// Shuffle keeps the tracks of an artist apart when it can. The draws are repeatable: each seed gives its own.

/** A repeatable draw from 0 to 1 (mulberry32). */
function seeded(seed: number): () => number {
  return () => {
    seed = (seed + 0x6d2b79f5) | 0;
    let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const named = (id: number) => ({ id, name: `A${id}` });
/** A track of the main artists `artists`; without any, it has none. */
const track = (id: number, artists: number[], disabled = false): QueueTrack => ({
  id,
  duration_ms: 1000,
  title: `T${id}`,
  disabled,
  artists: artists.map(named)
});
/** A list with `counts[i]` tracks of the artist i + 1, artist by artist. */
const library = (counts: number[]) =>
  counts.flatMap((n, i) => Array<number>(n).fill(i + 1)).map((artist, i) => track(i + 1, [artist]));

/** `tracks` shuffled from the first one. */
function shuffled(tracks: QueueTrack[], random: () => number): Queue {
  const q = new Queue(random);
  q.playNow(tracks);
  q.setShuffle(true);
  return q;
}

/** How many tracks play right after one of the same artist: disabled tracks do not play. */
function repeats(q: Queue): number {
  const artists = q.tracks.filter((t) => !t.disabled).map((t) => t.artists?.[0]?.id);
  return artists.filter((artist, i) => i > 0 && artist && artist === artists[i - 1]).length;
}
const ids = (q: Queue) => q.tracks.map((t) => t.id);
const seeds = Array.from({ length: 200 }, (_, i) => i + 1);
const mean = (numbers: number[]) => numbers.reduce((sum, n) => sum + n, 0) / numbers.length;

describe('shuffle keeps the artists apart', () => {
  it('10 artists with 10 tracks: from 9 repeats to almost none, with the same draws', () => {
    const tracks = library(Array(10).fill(10));
    const plain = seeds.map((seed) => {
      // The same draws on tracks whose artists the queue does not know.
      const unknown = tracks.map((t) => ({ ...t, artists: undefined }));
      const q = shuffled(unknown, seeded(seed));
      const artists = ids(q).map((id) => tracks[id - 1].artists![0].id);
      return artists.filter((artist, i) => artist === artists[i - 1]).length;
    });
    expect(mean(plain)).toBeGreaterThan(8);
    expect(mean(seeds.map((seed) => repeats(shuffled(tracks, seeded(seed)))))).toBeLessThan(0.5);
  });

  const tens = library(Array(10).fill(10));
  it.each([
    ['an artist with 4 tracks in 10', library([40, 10, 10, 10, 10, 10, 10]), 3],
    ['an artist with 7 tracks in 10', library([70, 10, 10, 10]), 41],
    ['a track in 3 without an artist', tens.map((t) => (t.id % 3 ? t : track(t.id, []))), 0.5],
    ['one artist alone', library([100]), 100],
    ['one track', library([1]), 1]
  ])('%s: every entry once, and it ends', (_, tracks, most) => {
    // The same track twice: two entries.
    const list = [...tracks, tracks[0]];
    const found = seeds.map((seed) => {
      const q = shuffled(list, seeded(seed));
      expect(q.current).toBe(tracks[0]);
      expect(new Set(q.entries.map((e) => e.key)).size).toBe(list.length);
      expect(ids(q).toSorted((a, b) => a - b)).toEqual([1, ...tracks.map((t) => t.id)]);
      return repeats(q);
    });
    expect(mean(found)).toBeLessThanOrEqual(most);
  });

  it('the first main artist counts, not the others or none', () => {
    // The draw 0 puts [b, c, d] after the current track as [c, d, b].
    const order = (...tracks: QueueTrack[]) => ids(shuffled(tracks, () => 0));
    // 3 has the artist 1 as its second: it follows 1. 4 would follow the same artist: 2 takes its place.
    expect(order(track(1, [1]), track(2, [1]), track(3, [2, 1]), track(4, [2]))).toEqual([
      1, 3, 2, 4
    ]);
    expect(order(track(1, []), track(2, []), track(3, []), track(4, []))).toEqual([1, 3, 4, 2]);
  });

  it('disabled tracks go last, as they put no distance between two tracks', () => {
    const q = shuffled(
      [track(1, [1]), track(2, [1]), track(3, [2], true), track(4, [2])],
      () => 0.99
    );
    expect(ids(q)).toEqual([1, 4, 2, 3]);
    q.setShuffle(false);
    expect(ids(q)).toEqual([1, 2, 3, 4]);
  });
});
