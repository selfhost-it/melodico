import type { Quality } from '../users/rights';
import type { Track } from './engine.svelte';
import { TIMEOUT } from './recovery';
import { release, slot, type Slot, type Voice } from './slot';
import { streamUrl, support, type Support } from './stream';

/** The two reusable audio elements and their streams. */
export class Elements {
  current: Slot;
  spare: Slot;
  #second: Slot;
  #unlocked = false;
  #support: Support;
  #quality: () => Quality;
  #currentQuality: Quality = 'original';
  #preloadQuality: Quality = 'original';
  #fetch: typeof fetch;

  constructor(
    create = () => new Audio(),
    fetch: typeof globalThis.fetch = (input, init) => globalThis.fetch(input, init),
    quality: () => Quality = () => 'original'
  ) {
    this.current = slot(create());
    this.spare = slot(create());
    this.#second = this.spare;
    this.#support = support(this.current.audio);
    this.#fetch = fetch;
    this.#quality = quality;
  }

  get preferredQuality() {
    return this.#quality();
  }

  /** Keep HEAD, seeks and retries on one quality, even if the preference changes. */
  selectQuality(): boolean {
    const quality = this.#quality();
    if (this.#currentQuality === quality) return false;
    this.#currentQuality = quality;
    this.current.kind = undefined;
    return true;
  }

  url(track: Track, next = false) {
    return streamUrl(track.id, this.#support, 0, next ? this.#quality() : this.#currentQuality);
  }

  volume(value: number): void {
    this.current.audio.volume = value;
    this.spare.audio.volume = value;
  }

  /** Safari needs both elements to have played in a user gesture before an automatic change. */
  unlock(): void {
    if (this.#unlocked || this.#second.track) return;
    this.#unlocked = true;
    this.#second.audio.play().catch(() => {});
    this.#second.audio.pause();
  }

  open(track: Track, at: number, retried: boolean, transcoded: boolean): void {
    const slot = this.current;
    if (slot.track?.id !== track.id) slot.kind = undefined;
    const offset = transcoded ? at : 0;
    Object.assign(slot, { track, offset, retried });
    // The start in the original file goes in the URL (a media fragment): WebKit drops a currentTime
    // set before the metadata.
    const start = at > offset ? `#t=${at.toFixed(3)}` : '';
    slot.audio.src = streamUrl(track.id, this.#support, offset, this.#currentQuality) + start;
  }

  /** HAVE_FUTURE_DATA is the first state that can start playback. */
  get canFade() {
    return this.spare.audio.readyState >= 3 && !this.spare.audio.error;
  }

  preloaded(track: Track): boolean {
    return this.spare.track?.id === track.id && this.#preloadQuality === this.#quality();
  }

  preload(track: Track): void {
    if (this.preloaded(track)) return;
    const spare = this.spare;
    Object.assign(spare, { track, offset: 0, retried: false, kind: undefined });
    spare.audio.preload = 'auto';
    this.#preloadQuality = this.#quality();
    spare.audio.src = streamUrl(track.id, this.#support, 0, this.#preloadQuality);
  }

  /** Use a successful preload if it still matches the queue. */
  promote(track: Track, overlap = false): boolean {
    const ready =
      this.spare.track?.id === track.id &&
      this.#preloadQuality === this.#currentQuality &&
      !this.spare.audio.error;
    if (ready) [this.current, this.spare] = [this.spare, this.current];
    if (!ready || !overlap) release(this.spare);
    return ready;
  }

  /** A rejected HEAD is a network failure. A refused or untyped response
   * returns null. Only a usable answer stays cached for this quality. */
  async streamKind(slot: Voice) {
    const url = streamUrl(slot.track!.id, this.#support, 0, this.#currentQuality);
    const kind = (slot.kind ??= this.#fetch(url, {
      method: 'HEAD',
      signal: AbortSignal.timeout(TIMEOUT)
    }).then((answer) => (answer.ok ? answer.headers.get('X-Melodico-Stream') : null)));
    const answer = await kind.catch(() => undefined);
    if (!answer && slot.kind === kind) slot.kind = undefined;
    return answer;
  }

  /** An open stream of unknown length has no ranges. */
  async transcoded(slot: Voice): Promise<boolean> {
    const answer = await this.streamKind(slot);
    return answer ? answer !== 'original' : slot.audio.duration === Infinity;
  }
}
