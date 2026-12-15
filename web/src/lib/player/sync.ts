import type { components } from '../api/schema';
import type { Player } from './player.svelte';

export type SavedQueue = components['schemas']['SavedQueue'];
export type NewQueue = components['schemas']['NewQueue'];

/** A change is saved this long after the last one (ms). */
export const SAVE_DELAY = 2000;
export const QUEUE_URL = '/api/me/queue';

export type SyncOptions = {
  fetch?: typeof fetch;
  /** `navigator.sendBeacon`; tests give their own. */
  beacon?: (url: string, body: Blob) => boolean;
};

/**
 * Keeps the queue of `player` on the server: `SAVE_DELAY` after the last change, at once
 * on a pause, and with `sendBeacon` when the page closes. Only a page that changed something, or is
 * playing, saves: a page left open on another device does not overwrite a newer queue when it closes.
 */
export class QueueSync {
  #dirty = false;
  #timer: ReturnType<typeof setTimeout> | undefined;
  #fetch: typeof fetch;
  #beacon: NonNullable<SyncOptions['beacon']>;
  /** The saves waiting for their answer: `flush` waits for them. */
  #saving = new Set<Promise<void>>();
  /** After `flush`, at sign-out: nothing more goes out, as it would get a 401. */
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

  /** The queue changed: saved after `SAVE_DELAY`, unless it changes again meanwhile. */
  changed(): void {
    this.#dirty = true;
    clearTimeout(this.#timer);
    this.#timer = setTimeout(() => void this.save(), SAVE_DELAY);
  }

  /** A pause: the position is saved at once, even if nothing else changed since the last save. */
  paused(): void {
    this.#dirty = true;
    void this.save();
  }

  /** Saves now what changed. A failed save is tried again at the next change, pause or close. */
  async save(): Promise<void> {
    clearTimeout(this.#timer);
    if (!this.#dirty || this.#closed) return;
    this.#dirty = false;
    const saving = this.#fetch(QUEUE_URL, {
      method: 'PUT',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(this.body())
    })
      .then((answer) => answer.ok)
      .catch(() => false)
      .then((ok) => {
        if (!ok) this.#dirty = true;
        this.#saving.delete(saving);
      });
    this.#saving.add(saving);
    await saving;
  }

  /**
   * Before a sign-out: saves what changed now, and resolves once every save has its answer.
   * Then nothing more goes out, not even a save that failed, so none reaches the server after the
   * session has ended, to a 401.
   */
  async flush(): Promise<void> {
    // As on leaving: the position of a playing track too.
    if (this.player.playing) this.#dirty = true;
    void this.save();
    this.#closed = true;
    await Promise.all(this.#saving);
  }

  /** The page closes or goes to the background: what changed, or the position of a playing track. */
  leave(): void {
    const state = this.player.engine.state;
    const playing = state === 'playing' || state === 'buffering' || state === 'loading';
    if (this.#closed || (!this.#dirty && !playing)) return;
    clearTimeout(this.#timer);
    const body = new Blob([JSON.stringify(this.body())], { type: 'application/json' });
    if (this.#beacon(QUEUE_URL, body)) this.#dirty = false;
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
  player.onchange = (now) => (now ? sync.paused() : sync.changed());
  void sync.restore();
  const leave = () => sync.leave();
  const hidden = () => {
    if (document.visibilityState === 'hidden') leave();
  };
  addEventListener('pagehide', leave);
  document.addEventListener('visibilitychange', hidden);
  const disconnect = () => {
    leave();
    player.onchange = undefined;
    removeEventListener('pagehide', leave);
    document.removeEventListener('visibilitychange', hidden);
  };
  return Object.assign(disconnect, { flush: () => sync.flush() });
}
