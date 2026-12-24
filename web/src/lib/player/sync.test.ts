import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { PlayerState } from './engine.svelte';
import { FakeAudio } from './fake-audio';
import { Player } from './player.svelte';
import type { QueueTrack } from './queue.svelte';
import { connect, QUEUE_URL, QueueSync, SAVE_DELAY, type SavedQueue } from './sync';

const track = (id: number): QueueTrack => ({ id, duration_ms: 100_000, title: `T${id}` });

type Call = { method: string; body?: unknown };
let calls: Call[];
let beacons: unknown[];
let saved: SavedQueue | null;
let failing: boolean;
/** While set, each PUT waits for it before its answer: a slow server. */
let gate: Promise<void> | null;

const fetch = (async (url: string, init?: RequestInit) => {
  if (url === QUEUE_URL) {
    calls.push({
      method: init?.method ?? 'GET',
      body: init?.body && JSON.parse(String(init.body))
    });
    if (failing) throw new TypeError('offline');
    if (!init?.method) return Response.json(saved);
    await gate;
    return new Response(null, { status: 204 });
  }
  return new Response(null, { headers: { 'X-Melodico-Stream': 'original' } });
}) as typeof globalThis.fetch;

const beacon = (_url: string, body: Blob) => {
  beacons.push(body);
  return true;
};

/** A player on simulated audio, saved through `fetch` and `beacon` above. */
function musicPlayer(): Player {
  return new Player({
    create: () => new FakeAudio() as unknown as HTMLAudioElement,
    fetch,
    storage: { getItem: () => null, setItem: () => {} }
  });
}

function setup(): { player: Player; sync: QueueSync } {
  const player = musicPlayer();
  const sync = new QueueSync(player, { fetch, beacon });
  player.onchange = (now) => (now ? sync.paused() : sync.changed());
  return { player, sync };
}

beforeEach(() => {
  vi.useFakeTimers();
  calls = [];
  beacons = [];
  saved = null;
  failing = false;
  gate = null;
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

const puts = () => calls.filter((c) => c.method === 'PUT');

describe('the queue saved on the server', () => {
  it.each([
    ['idle', 0],
    ['loading', 1],
    ['playing', 1],
    ['buffering', 1],
    ['paused', 0],
    ['error', 0]
  ] satisfies [PlayerState, number][])('pagehide and sign-out while %s', async (state, saves) => {
    const page = new EventTarget();
    vi.stubGlobal('document', new EventTarget());
    vi.stubGlobal('addEventListener', page.addEventListener.bind(page));
    vi.stubGlobal('removeEventListener', page.removeEventListener.bind(page));
    const player = musicPlayer();
    const disconnect = connect(player, { fetch, beacon });
    await vi.advanceTimersByTimeAsync(0);
    // Restoring a saved queue leaves it clean. Only active playback needs a position update.
    player.restore([track(1)], 0, 15);
    player.engine.state = state;
    page.dispatchEvent(new Event('pagehide'));
    expect(beacons).toHaveLength(saves);
    await disconnect.flush();
    page.dispatchEvent(new Event('pagehide'));
    disconnect();
    expect(puts()).toHaveLength(saves);
    expect(beacons).toHaveLength(saves);
  });

  it('waits for the changes to stop for two seconds, then saves once', async () => {
    const { player } = setup();
    player.play([track(1), track(2), track(3)], 1);
    player.add([track(4)]);
    await vi.advanceTimersByTimeAsync(SAVE_DELAY - 1);
    expect(puts()).toEqual([]);
    player.move(3, 0);
    await vi.advanceTimersByTimeAsync(SAVE_DELAY);
    expect(puts()).toEqual([
      { method: 'PUT', body: { track_ids: [4, 1, 2, 3], current_index: 2, position_ms: 0 } }
    ]);
    await vi.advanceTimersByTimeAsync(SAVE_DELAY * 2);
    expect(puts()).toHaveLength(1);
  });

  it('saves the position at once on a pause', async () => {
    const { player } = setup();
    player.play([track(1), track(2)]);
    player.engine.position = 12.5;
    player.pause();
    await vi.advanceTimersByTimeAsync(0);
    expect(puts()).toEqual([
      { method: 'PUT', body: { track_ids: [1, 2], current_index: 0, position_ms: 12_500 } }
    ]);
    await vi.advanceTimersByTimeAsync(SAVE_DELAY);
    expect(puts()).toHaveLength(1);
  });

  it('saves the position of a pause even when the queue was saved before it', async () => {
    const { player, sync } = setup();
    player.play([track(1), track(2)]);
    await vi.advanceTimersByTimeAsync(SAVE_DELAY);
    expect(puts()).toHaveLength(1);
    player.engine.position = 15;
    player.pause();
    await vi.advanceTimersByTimeAsync(0);
    expect(puts()[1]).toEqual({
      method: 'PUT',
      body: { track_ids: [1, 2], current_index: 0, position_ms: 15_000 }
    });
    // Saved: closing the paused page sends nothing more.
    sync.leave();
    expect(beacons).toEqual([]);
  });

  it('sends the position of a pause whose save failed when the page closes', async () => {
    const { player, sync } = setup();
    player.play([track(1)]);
    await vi.advanceTimersByTimeAsync(SAVE_DELAY);
    failing = true;
    player.engine.position = 42;
    player.pause();
    await vi.advanceTimersByTimeAsync(0);
    sync.leave();
    expect(beacons).toHaveLength(1);
    expect(JSON.parse(await (beacons[0] as Blob).text())).toEqual({
      track_ids: [1],
      current_index: 0,
      position_ms: 42_000
    });
  });

  it('tries a failed save again at the next chance', async () => {
    const { player, sync } = setup();
    failing = true;
    player.play([track(1)]);
    await vi.advanceTimersByTimeAsync(SAVE_DELAY);
    expect(puts()).toHaveLength(1);
    failing = false;
    await sync.save();
    expect(puts()).toHaveLength(2);
  });

  it('saves what changed at once, and waits for every save, before a sign-out', async () => {
    const { player, sync } = setup();
    player.play([track(1), track(2)]);
    player.engine.position = 8;
    await sync.flush();
    expect(puts()).toEqual([
      { method: 'PUT', body: { track_ids: [1, 2], current_index: 0, position_ms: 8000 } }
    ]);
    let open = () => {};
    gate = new Promise((resolve) => (open = resolve));
    const paused = setup();
    paused.player.play([track(1)]);
    paused.player.pause();
    let done = false;
    const flushed = paused.sync.flush().then(() => (done = true));
    await vi.advanceTimersByTimeAsync(SAVE_DELAY);
    // The pause is saving already: nothing more goes, and the flush waits for its answer.
    expect(puts()).toHaveLength(2);
    expect(done).toBe(false);
    open();
    await flushed;
    paused.sync.leave();
    expect(beacons).toEqual([]);
  });

  it('sends nothing more after the flush of a sign-out, not even a save that failed', async () => {
    const { player, sync } = setup();
    player.play([track(1), track(2)]);
    player.engine.position = 45;
    failing = true;
    await sync.flush();
    expect(puts()).toHaveLength(1);
    player.add([track(3)]);
    await vi.advanceTimersByTimeAsync(SAVE_DELAY);
    sync.leave();
    expect(puts()).toHaveLength(1);
    expect(beacons).toEqual([]);
  });

  it('an empty queue is saved empty', () => {
    const { player, sync } = setup();
    player.play([track(1)]);
    player.clear();
    expect(sync.body()).toEqual({ track_ids: [], current_index: 0, position_ms: 0 });
  });

  it('sends a beacon on leaving only for a change not saved yet, or a track playing', async () => {
    const { player, sync } = setup();
    sync.leave();
    expect(beacons).toHaveLength(0);
    player.play([track(1)]);
    sync.leave();
    expect(beacons).toHaveLength(1);
    await vi.advanceTimersByTimeAsync(SAVE_DELAY);
    expect(puts()).toEqual([]);
    player.pause();
    await vi.advanceTimersByTimeAsync(0);
    sync.leave();
    expect(beacons).toHaveLength(1);
  });
});

describe('the queue found again', () => {
  const answer = (tracks: QueueTrack[], current_index: number, position_ms: number) =>
    ({
      tracks,
      current_index,
      position_ms,
      updated_at: 1,
      changed_by: 'melodico web'
    }) as SavedQueue;

  it('comes back paused at its position, and nothing is saved', async () => {
    const { player, sync } = setup();
    saved = answer([track(1), track(2), track(3)], 1, 30_000);
    await sync.restore();
    expect(player.queue.tracks.map((t) => t.id)).toEqual([1, 2, 3]);
    expect(player.engine.track?.id).toBe(2);
    expect(player.engine.state).toBe('paused');
    expect(player.engine.position).toBe(30);
    expect(player.engine.next?.id).toBe(3);
    await vi.advanceTimersByTimeAsync(SAVE_DELAY);
    sync.leave();
    expect(puts()).toEqual([]);
    expect(beacons).toEqual([]);
  });

  it('gives way to what the user played meanwhile, and to a server that does not answer', async () => {
    const { player, sync } = setup();
    saved = answer([track(1)], 0, 0);
    player.play([track(5)]);
    await sync.restore();
    expect(player.queue.tracks.map((t) => t.id)).toEqual([5]);
    failing = true;
    const other = setup();
    await other.sync.restore();
    expect(other.player.queue.tracks).toEqual([]);
  });

  it('restores nothing, and throws nothing, when the page leaves while the answer comes', async () => {
    const { player } = setup();
    const aborted = new DOMException('The operation was aborted.', 'AbortError');
    const cut = (async () => ({
      ok: true,
      json: () => Promise.reject(aborted)
    })) as unknown as typeof globalThis.fetch;
    await new QueueSync(player, { fetch: cut, beacon }).restore();
    expect(player.queue.tracks).toEqual([]);
  });
});
