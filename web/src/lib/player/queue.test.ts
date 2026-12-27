import { beforeEach, describe, expect, it } from 'vitest';
import { toasts } from '../components/toast.svelte';
import { m } from '../paraglide/messages';
import { Queue, type QueueTrack } from './queue.svelte';

const track = (id: number, disabled = false): QueueTrack => ({
  id,
  duration_ms: 1000,
  title: `T${id}`,
  disabled
});
const ids = (queue: Queue) => queue.tracks.map((t) => t.id);
/** A queue of the tracks `list` (a negative id is a disabled track), playing from `start`. */
function queue(list: number[], start = 0, random?: () => number): Queue {
  const q = new Queue(random);
  q.playNow(
    list.map((id) => track(Math.abs(id), id < 0)),
    start
  );
  return q;
}
const messages = () => toasts.map((t) => t.message);

beforeEach(() => {
  toasts.splice(0);
});

describe('play now', () => {
  it('plays a list from an index', () => {
    const q = queue([1, 2, 3], 1);
    expect(q.current?.id).toBe(2);
    expect(q.peek()?.id).toBe(3);
  });

  it('starts from the first playable track at or after the index', () => {
    expect(queue([1, -2, 3], 1).current?.id).toBe(3);
    expect(queue([-1, -2]).current).toBeNull();
  });

  it('without a playable track there or after, keeps the queue as it is', () => {
    const q = queue([1, 2]);
    expect(q.playNow([track(3, true), track(4)], 0)?.id).toBe(4);
    expect(q.playNow([track(5), track(6, true)], 1)).toBeNull();
    expect(ids(q)).toEqual([3, 4]);
    expect(q.current?.id).toBe(4);
  });
});

describe('next and previous', () => {
  it('skips the disabled tracks both ways and stops at the ends', () => {
    const q = queue([1, -2, 3, -4]);
    expect(q.next()?.id).toBe(3);
    expect(q.next()).toBeNull();
    expect(q.current?.id).toBe(3);
    expect(q.previous()?.id).toBe(1);
    expect(q.previous()).toBeNull();
  });

  it('repeat all goes round, repeat one plays the track again when it ends', () => {
    const q = queue([1, 2, -3]);
    q.repeat = 'all';
    q.next();
    expect(q.peek()?.id).toBe(1);
    expect(q.next(true)?.id).toBe(1);
    expect(q.previous()?.id).toBe(2);
    q.repeat = 'one';
    expect(q.peek()?.id).toBe(2);
    expect(q.next(true)?.id).toBe(2);
    expect(q.next()).toBeNull();
  });

  it('a track disabled while queued is skipped, and plays again once enabled', () => {
    const q = queue([1, 2, 3]);
    q.setDisabled(2, true);
    expect(q.peek()?.id).toBe(3);
    q.setDisabled(2, false);
    expect(q.peek()?.id).toBe(2);
  });

  it('jumps to an entry, not to a disabled one', () => {
    const q = queue([1, -2, 3]);
    expect(q.jump(1)).toBeNull();
    expect(q.jump(2)?.id).toBe(3);
    expect(q.index).toBe(2);
  });
});

describe('play next and add to the queue', () => {
  it('plays next right after the current track, with the toast of the design', () => {
    const q = queue([1, 2]);
    q.playNext([track(5)]);
    q.playNext([track(6), track(7)], 'Album');
    expect(ids(q)).toEqual([1, 6, 7, 5, 2]);
    expect(messages()).toEqual([
      m.queue_play_next({ title: 'T5' }),
      m.queue_play_next({ title: 'Album' })
    ]);
  });

  it('adds at the end, with the toast of the design', () => {
    const q = queue([1]);
    q.add([track(2)]);
    expect(ids(q)).toEqual([1, 2]);
    expect(messages()).toEqual([m.queue_added({ title: 'T2' })]);
  });

  it('leaves the disabled tracks out, and says nothing when none is left', () => {
    const q = queue([1]);
    q.add([track(2, true)]);
    q.playNext([track(3, true), track(4)]);
    expect(ids(q)).toEqual([1, 4]);
    expect(messages()).toEqual([m.queue_play_next({ title: 'T4' })]);
  });

  it('fills an empty queue, which then starts from its first track', () => {
    const q = new Queue();
    q.add([track(1), track(2)]);
    expect(q.current).toBeNull();
    expect(q.next()?.id).toBe(1);
  });
});

describe('remove, reorder and clear', () => {
  it('removes an entry; the current one stays current', () => {
    const q = queue([1, 2, 3], 1);
    expect(q.remove(0)).toBe(false);
    expect(ids(q)).toEqual([2, 3]);
    expect(q.current?.id).toBe(2);
  });

  it('removing the current entry makes the next playable one current', () => {
    const q = queue([1, 2, -3, 4], 1);
    expect(q.remove(1)).toBe(true);
    expect(q.current?.id).toBe(4);
    expect(q.remove(2)).toBe(true);
    expect(q.current).toBeNull();
  });

  it('moves an entry; the current one stays current', () => {
    const q = queue([1, 2, 3], 0);
    q.move(0, 2);
    expect(ids(q)).toEqual([2, 3, 1]);
    expect(q.current?.id).toBe(1);
    q.move(1, 0);
    expect(ids(q)).toEqual([3, 2, 1]);
    q.move(0, 5);
    expect(ids(q)).toEqual([3, 2, 1]);
  });

  it('the same track twice is two entries', () => {
    const q = queue([1, 2]);
    q.add([track(1)]);
    q.move(2, 1);
    expect(ids(q)).toEqual([1, 1, 2]);
    expect(q.index).toBe(0);
  });

  it('clears everything', () => {
    const q = queue([1, 2]);
    q.clear();
    expect(ids(q)).toEqual([]);
    expect(q.current).toBeNull();
    expect(q.next()).toBeNull();
  });
});

describe('shuffle', () => {
  // Fisher-Yates with 0 always takes the first remaining entry: [b, c, d] becomes [c, d, b].
  const zero = () => 0;

  it('mixes the others after the current track, and off brings the order back', () => {
    const q = queue([1, 2, 3, 4], 2, zero);
    q.setShuffle(true);
    expect(ids(q)).toEqual([3, 2, 4, 1]);
    expect(q.current?.id).toBe(3);
    q.next();
    q.setShuffle(false);
    expect(ids(q)).toEqual([1, 2, 3, 4]);
    expect(q.current?.id).toBe(2);
  });

  it('keeps every track once, whatever the draw', () => {
    const q = queue([1, 2, 3, 4, 5, 6], 0);
    q.setShuffle(true);
    expect(q.current?.id).toBe(1);
    expect([...ids(q)].sort()).toEqual([1, 2, 3, 4, 5, 6]);
  });

  it('a new list plays in its order, and shuffle goes off', () => {
    const q = queue([1, 2, 3, 4], 0, zero);
    q.setShuffle(true);
    q.playNow([track(5), track(6), track(7)], 1);
    expect(q.shuffle).toBe(false);
    expect(ids(q)).toEqual([5, 6, 7]);
    expect(q.current?.id).toBe(6);
  });

  it('a new list plays shuffled from a playable track at random', () => {
    const list = [track(1, true), track(2), track(3), track(4)];
    expect(new Queue(zero).playShuffled(list)?.id).toBe(2);
    const q = queue([8, 9], 0, () => 0.99);
    // Shuffle already on: the new list is mixed all the same.
    for (const on of [false, true]) {
      expect(q.shuffle).toBe(on);
      expect(q.playShuffled(list)?.id).toBe(4);
      expect(ids(q)).toEqual([4, 2, 3, 1]);
    }
    q.setShuffle(false);
    expect(ids(q)).toEqual([1, 2, 3, 4]);
    expect(q.current?.id).toBe(4);
  });

  it('with nothing to play says so, and leaves the queue and shuffle as they are', () => {
    for (const on of [false, true]) {
      const q = queue([1, 2, 3], 1);
      q.setShuffle(on);
      const before = q.entries;
      expect(q.playShuffled([])).toBeNull();
      expect(q.playShuffled([track(7, true)])).toBeNull();
      expect([q.entries, q.shuffle, q.current?.id]).toEqual([before, on, 2]);
      expect(q.playNow([track(7, true)])).toBeNull();
      expect(q.shuffle).toBe(on);
    }
    expect(messages()).toEqual(Array(4).fill(m.queue_shuffle_empty()));
  });

  it('what is added, removed or moved while shuffled stays so in the order', () => {
    const q = queue([1, 2, 3], 0, zero);
    q.setShuffle(true);
    q.playNext([track(8)]);
    q.add([track(9)]);
    q.remove(ids(q).indexOf(2));
    q.move(1, 2);
    q.setShuffle(false);
    expect(ids(q)).toEqual([1, 8, 3, 9]);
    expect(q.current?.id).toBe(1);
  });
});

it('restores a saved queue as it was, without shuffle', () => {
  const q = new Queue();
  q.setShuffle(true);
  q.restore([track(1), track(2)], 1);
  expect(q.shuffle).toBe(false);
  expect(q.current?.id).toBe(2);
  q.restore([], 3);
  expect(q.index).toBe(-1);
  q.restore([track(1), track(2, true), track(3)], 1);
  expect(q.current?.id).toBe(3);
});
