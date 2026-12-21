import type { components } from '../api/schema';
import { toast } from '../components/toast.svelte';
import { m } from '../paraglide/messages';

/**
 * A track of the queue: what the engine plays, the toasts name and the user may have disabled. The
 * tracks of the library also carry what the island shows: artists, album, cover, format and year.
 */
export type QueueTrack = {
  id: number;
  duration_ms: number;
  title: string;
  disabled?: boolean;
} & Partial<
  Pick<
    components['schemas']['Track'],
    'album' | 'album_id' | 'artists' | 'cover_hash' | 'quality' | 'replay_gain' | 'year'
  >
>;

/** "Ripeti": no, the whole queue, the current track. */
export type Repeat = 'off' | 'all' | 'one';

/** A copy of `list` with `count` items removed at `at` and `items` put there. */
function spliced<E>(list: E[], at: number, count: number, items: E[] = []): E[] {
  return [...list.slice(0, at), ...items, ...list.slice(at + count)];
}

/** A place in the queue: the same track can be there twice, each entry has its own key. */
type Entry<T> = { key: number; track: T };

/**
 * The play queue of the web player: the tracks in the order they play, the current one,
 * shuffle and repeat. Disabled tracks stay in the queue but are skipped. Shuffle mixes the other
 * tracks after the current one and keeps the order it had, which turning it off brings back.
 * See docs/streaming.md, "Queue".
 */
export class Queue<T extends QueueTrack = QueueTrack> {
  /** In the order they play. Replaced on each change, never changed in place. */
  entries: Entry<T>[] = $state.raw([]);
  /** The entry playing or paused; -1 for none. */
  index = $state(-1);
  shuffle = $state(false);
  repeat: Repeat = $state('off');
  /** With shuffle on, the order before it: the same entries. */
  #order: Entry<T>[] = [];
  #key = 0;
  #random: () => number;

  /** `random` gives the shuffle, from 0 to 1; tests give their own. */
  constructor(random: () => number = Math.random) {
    this.#random = random;
  }

  get current(): T | null {
    return this.entries[this.index]?.track ?? null;
  }

  get tracks(): T[] {
    return this.entries.map((e) => e.track);
  }

  /**
   * Plays `tracks` from `start` (an album, a playlist, a list): the first playable track there or after.
   * Without one the queue stays as it is, and the answer is null.
   */
  playNow(tracks: T[], start = 0): T | null {
    const at = tracks.findIndex((track, i) => i >= start && !track.disabled);
    if (at < 0) return null;
    this.#order = this.entries = tracks.map((track) => this.#entry(track));
    this.index = at;
    if (this.shuffle) this.#mix();
    return this.current;
  }

  /**
   * The queue saved on the server, as it was: its order, the current track. A current track disabled
   * since gives its place to the first playable one after it.
   */
  restore(tracks: T[], index: number): void {
    this.shuffle = false;
    this.#order = this.entries = tracks.map((track) => this.#entry(track));
    this.index = this.#find(Math.max(index, 0) - 1, 1, false) ?? -1;
  }

  /** "Riproduci dopo": `tracks` play right after the current one. `label` names them in the toast (else the first track). */
  playNext(tracks: T[], label?: string): void {
    const added = this.#playable(tracks);
    if (!added.length) return;
    const current = this.entries[this.index];
    this.entries = spliced(this.entries, this.index + 1, 0, added);
    if (this.shuffle) {
      const at = current ? this.#order.indexOf(current) + 1 : this.#order.length;
      this.#order = spliced(this.#order, at, 0, added);
    } else this.#order = this.entries;
    toast(m.queue_play_next({ title: label ?? added[0].track.title }));
  }

  /** "Aggiungi alla coda": `tracks` play at the end. `label` names them in the toast. */
  add(tracks: T[], label?: string): void {
    const added = this.#playable(tracks);
    if (!added.length) return;
    this.entries = [...this.entries, ...added];
    this.#order = this.shuffle ? [...this.#order, ...added] : this.entries;
    toast(m.queue_added({ title: label ?? added[0].track.title }));
  }

  /** Removes the entry `i`. True when it was the current one: the next playable one takes its place. */
  remove(i: number): boolean {
    const entry = this.entries[i];
    if (!entry) return false;
    const current = i === this.index;
    this.entries = spliced(this.entries, i, 1);
    this.#order = this.shuffle ? this.#order.filter((e) => e !== entry) : this.entries;
    if (i < this.index) this.index--;
    else if (current) this.index = this.#find(i - 1, 1, this.repeat === 'all') ?? -1;
    return current;
  }

  /** Moves the entry `from` to `to` (dragged, or moved with the keyboard); the current one stays current. */
  move(from: number, to: number): void {
    const entry = this.entries[from];
    if (!entry || to < 0 || to >= this.entries.length || from === to) return;
    const current = this.entries[this.index];
    this.entries = spliced(spliced(this.entries, from, 1), to, 0, [entry]);
    if (!this.shuffle) this.#order = this.entries;
    this.index = current ? this.entries.indexOf(current) : -1;
  }

  clear(): void {
    this.#order = this.entries = [];
    this.index = -1;
  }

  /**
   * Moves to the next playable track and returns it; null at the end, where the queue stays on the
   * last one. `ended`: the current one ended by itself, so "ripeti uno" plays it again.
   */
  next(ended = false): T | null {
    const at = this.#after(ended);
    if (at === null) return null;
    this.index = at;
    return this.current;
  }

  /** What `next(true)` would play, without moving: the track the engine preloads. */
  peek(): T | null {
    const at = this.#after(true);
    return at === null ? null : this.entries[at].track;
  }

  /** Moves to the previous playable track and returns it; null at the start. */
  previous(): T | null {
    const at = this.#find(this.index, -1, this.repeat === 'all');
    if (at === null) return null;
    this.index = at;
    return this.current;
  }

  /** Plays the entry `i`, if it is playable. */
  jump(i: number): T | null {
    const track = this.entries[i]?.track;
    if (!track || track.disabled) return null;
    this.index = i;
    return track;
  }

  setShuffle(on: boolean): void {
    if (on === this.shuffle) return;
    this.shuffle = on;
    if (on) return this.#mix();
    const current = this.entries[this.index];
    this.entries = this.#order;
    this.index = current ? this.entries.indexOf(current) : -1;
  }

  /** A track disabled or enabled again by the user, wherever it is in the queue. */
  setDisabled(id: number, disabled: boolean): void {
    let changed = false;
    for (const entry of this.#order) {
      if (entry.track.id === id && !!entry.track.disabled !== disabled) {
        entry.track = { ...entry.track, disabled };
        changed = true;
      }
    }
    if (changed) this.entries = [...this.entries];
  }

  #entry(track: T): Entry<T> {
    return { key: ++this.#key, track };
  }

  #playable(tracks: T[]): Entry<T>[] {
    return tracks.filter((t) => !t.disabled).map((t) => this.#entry(t));
  }

  /** The entry after the current one: itself again with "ripeti uno" at its end. */
  #after(ended: boolean): number | null {
    const current = this.entries[this.index]?.track;
    if (ended && this.repeat === 'one' && current && !current.disabled) return this.index;
    return this.#find(this.index, 1, this.repeat === 'all');
  }

  /** The first playable entry from `from` in direction `step` (`from` excluded); `wrap` goes round. */
  #find(from: number, step: 1 | -1, wrap: boolean): number | null {
    const n = this.entries.length;
    for (let k = 1; k <= n; k++) {
      let i = from + step * k;
      if (i < 0 || i >= n) {
        if (!wrap) return null;
        i = ((i % n) + n) % n;
      }
      if (!this.entries[i].track.disabled) return i;
    }
    return null;
  }

  /** Shuffle: the current entry first, the others mixed after it (Fisher-Yates). */
  #mix(): void {
    this.#order = this.entries;
    const current = this.entries[this.index];
    const rest = this.entries.filter((e) => e !== current);
    for (let i = rest.length - 1; i > 0; i--) {
      const j = Math.floor(this.#random() * (i + 1));
      [rest[i], rest[j]] = [rest[j], rest[i]];
    }
    this.entries = current ? [current, ...rest] : rest;
    this.index = current ? 0 : -1;
  }
}
