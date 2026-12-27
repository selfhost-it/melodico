import type { components } from '../api/schema';
import { playbackId } from './gesture';
import type { Change, Player } from './player.svelte';

export type SavedQueue = components['schemas']['SavedQueue'];
export type NewQueue = components['schemas']['NewQueue'];

/** An automatic change is saved this long after the last one (ms). */
export const SAVE_DELAY = 2000;
export const QUEUE_URL = '/api/me/queue';

export type SyncOptions = {
  fetch?: typeof fetch;
  /** `navigator.sendBeacon`; tests give their own. */
  beacon?: (url: string, body: Blob) => boolean;
};

/**
 * Keeps the queue of `player` on the server. A choice or a pause saves at once, an automatic change
 * after `SAVE_DELAY`, a closing page with `sendBeacon`. Only a page that changed something, or is
 * playing, saves. Each save tells whether the user changed something here: the server ignores the others
 * once another device changed the queue.
 */
export class QueueSync {
  #dirty = false;
  /** A change of the user that no request has sent yet. */
  #chosen = false;
  /** Each PUT and beacon follows all earlier choices on this page, even in reverse delivery. */
  #client = playbackId();
  #sequence = 0;
  /** A pause can reach the server before the choice that will give this page the queue. */
  #claim?: Promise<void>;
  #repeat = false;
  /** Bytes of pending queue PUTs that can outlive the page. */
  #keepalive = 0;
  #timer: ReturnType<typeof setTimeout> | undefined;
  #fetch: typeof fetch;
  #beacon: NonNullable<SyncOptions['beacon']>;
  /** The saves waiting for their answer: `flush` waits for them. */
  #saving = new Set<Promise<void>>();
  /** The queue just before sign-out stops the engine and resets its position. */
  #final?: NewQueue;
  #closed = false;

  constructor(
    readonly player: Player,
    {
      fetch = (input, init) => globalThis.fetch(input, init),
      beacon = (url, body) => navigator.sendBeacon(url, body)
    }: SyncOptions = {}
  ) {
    this.#fetch = fetch;
    this.#beacon = beacon;
  }

  /** What the server keeps: the tracks, the current one and the position in it. */
  body(): NewQueue {
    const { queue, engine } = this.player;
    const current = queue.index >= 0;
    return {
      track_ids: queue.tracks.map((t) => t.id),
      current_index: current ? queue.index : 0,
      position_ms: current ? Math.round(engine.position * 1000) : 0
    };
  }

  changed(change: Change): void {
    if (this.#closed || this.#final) return;
    this.#dirty = true;
    clearTimeout(this.#timer);
    if (change === 'pause') return void this.save();
    if (change === 'gesture') {
      // Group the synchronous edits of one action. A timer could wake after Play on another device.
      if (this.#chosen) return;
      this.#chosen = true;
      queueMicrotask(() => {
        if (this.#chosen) void this.save();
      });
    } else this.#timer = setTimeout(() => void this.save(), SAVE_DELAY);
  }

  /** What a save sends: the queue, and whether the page saves it on its own. */
  #message(): string {
    this.#repeat = !!this.#claim && !this.#chosen;
    const page = { client_id: this.#client, sequence: ++this.#sequence, automatic: !this.#chosen };
    return JSON.stringify({ ...(this.#final ?? this.body()), ...page } satisfies NewQueue);
  }

  /** Saves now what changed. A failed save is tried again at the next change, pause or close. */
  async save(): Promise<void> {
    clearTimeout(this.#timer);
    if (!this.#dirty || this.#closed) return;
    this.#dirty = false;
    const chosen = this.#chosen;
    const body = this.#message();
    // A lost response does not mean that the server missed the choice.
    this.#chosen = false;
    // An immediate close can cancel a choice before the server sees it. The browser allows
    // 64 KiB of keepalive bodies in flight. Queue JSON contains only ASCII keys and numbers.
    const keepalive = this.#keepalive + body.length <= 64 * 1024;
    if (keepalive) this.#keepalive += body.length;
    const saving = this.#fetch(QUEUE_URL, {
      method: 'PUT',
      keepalive,
      headers: { 'Content-Type': 'application/json' },
      body
    })
      .then((answer) => answer.ok)
      .catch(() => false)
      .then((ok) => {
        if (keepalive) this.#keepalive -= body.length;
        if (!ok) this.#dirty = true;
        this.#saving.delete(saving);
      });
    this.#saving.add(saving);
    if (chosen) this.#claim = saving;
    await saving;
    if (this.#claim === saving) {
      this.#claim = undefined;
      // A 204 may mean the server ignored a pause that overtook Play. Only retry as automatic.
      if (this.#repeat && !this.#chosen && !this.#closed) {
        this.#dirty = true;
        await this.save();
      }
    }
  }

  /**
   * Before a sign-out: saves what changed now, and resolves once every save has its answer.
   * Then nothing more goes out, not even a save that failed, so none reaches the server after the
   * session has ended, to a 401.
   */
  async flush(): Promise<void> {
    this.#final ??= this.body();
    clearTimeout(this.#timer);
    // As on leaving: the position of a playing track too.
    if (this.player.playing) this.#dirty = true;
    if (this.#claim && !this.#chosen) await this.#claim;
    void this.save();
    this.close();
    await Promise.all(this.#saving);
  }

  /** Also called when sign-out stops waiting. A late response must never start another PUT. */
  close(): void {
    this.#closed = true;
    clearTimeout(this.#timer);
  }

  /** The page closes or goes to the background: what changed, or the position of a playing track. */
  leave(): void {
    if (this.#closed || this.#final || (!this.#dirty && !this.player.playing)) return;
    clearTimeout(this.#timer);
    const body = new Blob([this.#message()], { type: 'application/json' });
    if (this.#beacon(QUEUE_URL, body)) {
      this.#dirty = false;
      this.#chosen = false;
    } else {
      // The browser did not queue the beacon. Try a regular PUT while the page is still here.
      this.#dirty = true;
      void this.save();
    }
  }

  /**
   * The saved queue, null if the server does not answer, or if the page leaves before the answer is
   * read: Firefox then fails the read with an AbortError, which nobody else would catch.
   */
  async load(): Promise<SavedQueue | null> {
    try {
      const answer = await this.#fetch(QUEUE_URL);
      return answer.ok ? ((await answer.json()) as SavedQueue) : null;
    } catch {
      return null;
    }
  }

  /** Shows the saved queue paused at its position, unless the user played something meanwhile. */
  async restore(): Promise<void> {
    const saved = await this.load();
    if (this.#closed || this.#final) return;
    if (!saved?.tracks.length || this.player.queue.entries.length) return;
    this.player.restore(saved.tracks, saved.current_index, saved.position_ms / 1000);
  }
}

/**
 * Connects `player` to the server: restores the saved queue, then saves each change, and the
 * position when the page closes or hides. Returns the function that disconnects it, with the
 * `flush` of its QueueSync.
 */
export function connect(
  player: Player,
  options?: SyncOptions
): (() => void) & { flush: () => Promise<void> } {
  const sync = new QueueSync(player, options);
  player.onchange = (change) => sync.changed(change);
  void sync.restore();
  const leave = () => sync.leave();
  const hidden = () => {
    if (document.visibilityState === 'hidden') leave();
  };
  addEventListener('pagehide', leave);
  document.addEventListener('visibilitychange', hidden);
  const disconnect = () => {
    leave();
    sync.close();
    player.onchange = undefined;
    removeEventListener('pagehide', leave);
    document.removeEventListener('visibilitychange', hidden);
  };
  return Object.assign(disconnect, { flush: () => sync.flush() });
}
