import { afterEach, expect, it, vi } from 'vitest';
import { FakeAudio } from './fake-audio';
import { Player } from './player.svelte';
import { connect, QueueSync, SAVE_DELAY, type NewQueue, type SyncOptions } from './sync';

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

function setup(gate?: Promise<void>) {
  vi.useFakeTimers();
  const writes: NewQueue[] = [];
  const kept: (boolean | undefined)[] = [];
  const player = new Player({
    create: () => new FakeAudio() as unknown as HTMLAudioElement,
    fetch: async () => new Response(null, { headers: { 'X-Melodico-Stream': 'original' } }),
    storage: { getItem: () => null, setItem: () => {} }
  });
  const options: SyncOptions = {
    fetch: async (_, init) => {
      if (!init?.body) return Response.json(null);
      writes.push(JSON.parse(String(init.body)));
      kept.push(init.keepalive);
      await gate;
      return new Response(null, { status: 204 });
    },
    beacon: () => false
  };
  const sync = new QueueSync(player, options);
  player.onchange = (change) => sync.changed(change);
  return { player, sync, writes, kept, options };
}

it('orders a new choice and an automatic save on the same page', async () => {
  const { player, writes } = setup();
  player.play([{ id: 1, duration_ms: 100_000, title: 'First' }]);
  await vi.advanceTimersByTimeAsync(SAVE_DELAY);
  player.pause();
  player.play([{ id: 2, duration_ms: 100_000, title: 'Second' }]);
  await vi.advanceTimersByTimeAsync(SAVE_DELAY);
  expect(writes.map((w) => w.automatic)).toEqual([false, true, false]);
  expect(writes[1].client_id).toBe(writes[0].client_id);
  expect(writes[2].client_id).toBe(writes[0].client_id);
  expect(writes.map((w) => w.sequence)).toEqual([1, 2, 3]);
});

it('sends the choice by PUT if the browser refuses a beacon', async () => {
  const { player, sync, writes } = setup();
  player.play([{ id: 1, duration_ms: 100_000, title: 'First' }]);
  sync.leave();
  expect(writes.map((w) => w.automatic)).toEqual([false]);
  await vi.advanceTimersByTimeAsync(SAVE_DELAY);
  expect(writes).toHaveLength(1);
});

it.each(['play', 'edit'])('keeps a queue %s alive after dispatch', async (act) => {
  const gate = Promise.withResolvers<void>();
  const { player, sync, writes, kept } = setup(gate.promise);
  const tracks = [{ id: 1, duration_ms: 100_000, title: 'First' }];
  if (act === 'play') player.play(tracks);
  else player.add(tracks);
  await vi.advanceTimersByTimeAsync(0);
  sync.leave();
  gate.resolve();
  await vi.advanceTimersByTimeAsync(0);
  expect(kept[0]).toBe(true);
  expect(writes.filter((w) => !w.automatic)).toHaveLength(1);
});

it('repeats a pause automatically after the pending choice settles', async () => {
  const gate = Promise.withResolvers<void>();
  const { player, writes } = setup(gate.promise);
  player.play([{ id: 1, duration_ms: 100_000, title: 'First' }]);
  await vi.advanceTimersByTimeAsync(0);
  player.engine.position = 5;
  player.pause();
  // The phone still owns the queue when the server receives the pause first.
  expect(writes.map((w) => w.automatic)).toEqual([false, true]);
  gate.resolve();
  await vi.advanceTimersByTimeAsync(0);
  expect(writes[2]).toMatchObject({ automatic: true, sequence: 3, position_ms: 5000 });
});

it('uses ordinary PUTs beyond the keepalive budget for outstanding queue saves', async () => {
  const gate = Promise.withResolvers<void>();
  const { player, kept } = setup(gate.promise);
  const tracks = Array.from({ length: 6000 }, (_, i) => ({
    id: 100000 + i,
    duration_ms: 100_000,
    title: 'Track'
  }));
  player.add(tracks);
  await vi.advanceTimersByTimeAsync(0);
  player.move(2, 1);
  await vi.advanceTimersByTimeAsync(0);
  gate.resolve();
  await vi.advanceTimersByTimeAsync(0);
  player.add(tracks);
  await vi.advanceTimersByTimeAsync(0);
  expect(kept).toEqual([true, false, false]);
});

it.each(['playing', 'paused'])('freezes the queue position at sign-out when %s', async (state) => {
  const gate = Promise.withResolvers<void>();
  const { player, sync, writes } = setup(gate.promise);
  player.play([{ id: 1, duration_ms: 300_000, title: 'First' }]);
  await vi.advanceTimersByTimeAsync(0);
  player.seek(120);
  await vi.advanceTimersByTimeAsync(0);
  if (state === 'paused') player.pause();
  const flushed = sync.flush();
  player.engine.stop();
  gate.resolve();
  await flushed;
  expect(writes.at(-1)).toMatchObject({ automatic: true, position_ms: 120_000 });
});

it.each(['timeout', 'disconnect'])('never sends a late save after %s', async (mode) => {
  vi.stubGlobal('document', new EventTarget());
  vi.stubGlobal('addEventListener', vi.fn());
  vi.stubGlobal('removeEventListener', vi.fn());
  const gate = Promise.withResolvers<void>();
  const { player, writes, options } = setup(gate.promise);
  const disconnect = connect(player, options);
  await vi.advanceTimersByTimeAsync(0);
  player.play([{ id: 1, duration_ms: 100_000, title: 'First' }]);
  await vi.advanceTimersByTimeAsync(0);
  player.pause();
  const flushed = mode === 'timeout' ? disconnect.flush() : undefined;
  player.engine.stop();
  await vi.advanceTimersByTimeAsync(10_000);
  expect(writes).toHaveLength(2);
  disconnect();
  gate.resolve();
  await flushed;
  await vi.advanceTimersByTimeAsync(0);
  expect(writes).toHaveLength(2);
});
