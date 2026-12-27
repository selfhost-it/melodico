import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { PlayerState } from './engine.svelte';
import { FakeAudio } from './fake-audio';
import { Player } from './player.svelte';
import type { QueueTrack } from './queue.svelte';
import { connect, QUEUE_URL, QueueSync, SAVE_DELAY, type SavedQueue } from './sync';

const track = (id: number): QueueTrack => ({ id, duration_ms: 100_000, title: `T${id}` });

type Call = { method: string; body?: unknown };
let calls: Call[];
/** Whether each PUT said that the page saves on its own. */
let automatic: boolean[];
let audios: FakeAudio[];
let beacons: unknown[];
let saved: SavedQueue | null;
let failing: boolean;
/** While set, each PUT waits for it before its answer: a slow server. */
let gate: Promise<void> | null;

const fetch = (async (url: string, init?: RequestInit) => {
  if (url === QUEUE_URL) {
    if (init?.body) {
      const { client_id, automatic: own, ...body } = JSON.parse(String(init.body));
      expect(client_id).toBeGreaterThanOrEqual(0);
      delete body.sequence;
      automatic.push(own);
      calls.push({ method: init.method!, body });
    } else calls.push({ method: 'GET' });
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
    create: () => {
      audios.push(new FakeAudio());
      return audios.at(-1) as unknown as HTMLAudioElement;
    },
    fetch,
    storage: { getItem: () => null, setItem: () => {} },
    random: () => 0
  });
}

function setup(): { player: Player; sync: QueueSync } {
  const player = musicPlayer();
  const sync = new QueueSync(player, { fetch, beacon });
  player.onchange = (change) => sync.changed(change);
  return { player, sync };
}

beforeEach(() => {
  vi.useFakeTimers();
  calls = [];
  automatic = [];
  audios = [];
  beacons = [];
  saved = null;
  failing = false;
  gate = null;
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

// Recovery can reach the server, but the browser cannot decode the audio it serves.
function failTrack(): void {
  vi.stubGlobal('addEventListener', vi.fn());
  audios[0].fail(3);
}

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

  it('sends a choice before sleep and debounces automatic changes for two seconds', async () => {
    const { player } = setup();
    player.play([track(1), track(2), track(3)], 1);
    player.add([track(4)]);
    player.move(3, 0);
    await vi.advanceTimersByTimeAsync(0);
    expect(puts()).toEqual([
      { method: 'PUT', body: { track_ids: [4, 1, 2, 3], current_index: 2, position_ms: 0 } }
    ]);
    vi.setSystemTime(Date.now() + 3_600_000);
    player.setRepeat('all');
    await vi.advanceTimersByTimeAsync(SAVE_DELAY - 1);
    player.setRepeat('one');
    await vi.advanceTimersByTimeAsync(SAVE_DELAY - 1);
    expect(automatic).toEqual([false]);
    await vi.advanceTimersByTimeAsync(1);
    expect(automatic).toEqual([false, true]);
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
    expect(JSON.parse(await (beacons[0] as Blob).text())).toMatchObject({
      track_ids: [1],
      current_index: 0,
      position_ms: 42_000,
      automatic: true
    });
  });

  it.each<[string, (p: Player) => void, boolean]>([
    ['Play after a pause', (p) => p.toggle(), false],
    ['another track', (p) => p.jump(2), false],
    ['a seek', (p) => p.seek(30), false],
    ['a change of the queue', (p) => p.add([track(4)]), false],
    ['shuffle', (p) => p.setShuffle(true), false],
    ['the end of a track', () => audios[0].emit('ended'), true],
    ['a track that cannot be decoded', failTrack, true],
    ['a pause', (p) => p.pause(), true],
    ['repeat', (p) => p.setRepeat('all'), true]
  ])('tells whether the user changed something: %s', async (name, act, own) => {
    const { player } = setup();
    player.play([track(1), track(2), track(3)]);
    audios[0].emit('playing');
    if (name === 'Play after a pause') player.pause();
    await vi.advanceTimersByTimeAsync(SAVE_DELAY);
    expect(automatic).toEqual([false]);
    act(player);
    await vi.advanceTimersByTimeAsync(SAVE_DELAY);
    expect(automatic).toEqual([false, own]);
  });

  it('does not send Play again when hidden while its answer is pending', async () => {
    const { player, sync } = setup();
    const answer = Promise.withResolvers<void>();
    gate = answer.promise;
    player.play([track(1), track(2)]);
    audios[0].emit('playing');
    await vi.advanceTimersByTimeAsync(SAVE_DELAY);
    sync.leave();
    player.pause();
    player.resume();
    await vi.advanceTimersByTimeAsync(SAVE_DELAY);
    answer.resolve();
    await vi.advanceTimersByTimeAsync(0);
    expect(JSON.parse(await (beacons[0] as Blob).text())).toMatchObject({ automatic: true });
    expect(automatic).toEqual([false, true, false]);
  });

  it('a lost answer to Play leaves the next queue save automatic', async () => {
    const { player, sync } = setup();
    failing = true;
    player.play([track(1)]);
    await vi.advanceTimersByTimeAsync(SAVE_DELAY);
    player.pause();
    await vi.advanceTimersByTimeAsync(0);
    failing = false;
    await sync.save();
    expect(automatic).toEqual([false, true, true]);
  });

  it('Play without a queue leaves the one on the server as it is', async () => {
    const { player, sync } = setup();
    player.resume();
    await vi.advanceTimersByTimeAsync(SAVE_DELAY);
    sync.leave();
    expect([calls, beacons]).toEqual([[], []]);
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

  it('a shuffled queue comes back as it was saved, with its changes and a track twice', async () => {
    const { player, sync } = setup();
    // The draw 0 plays 1, 3, 4, 5, 6, 2.
    player.shuffle([1, 2, 3, 4, 5, 6].map(track));
    player.playNext([track(7)]);
    player.add([track(3), track(8)]);
    player.remove(3);
    player.move(2, 4);
    // The second time of the track 3: only the index tells which one plays.
    player.jump(6);
    player.engine.position = 12;
    player.pause();
    const body = sync.body();
    expect(body).toEqual({
      track_ids: [1, 7, 5, 6, 3, 2, 3, 8],
      current_index: 6,
      position_ms: 12_000
    });
    expect(puts()).toEqual([{ method: 'PUT', body }]);

    saved = answer(body.track_ids.map(track), 6, 12_000);
    const other = setup();
    await other.sync.restore();
    expect(other.sync.body()).toEqual(body);
    // The server keeps the order alone: shuffle is off, and its button mixes this order.
    expect(other.player.queue.shuffle).toBe(false);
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
