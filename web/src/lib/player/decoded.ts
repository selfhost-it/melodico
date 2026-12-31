import type { Track } from './engine.svelte';
import type { Elements } from './elements';
import type { Graph } from './graph';
import { BufferAudio } from './buffer-audio';
import { Decoder, type Entry, withinDecodeLimit } from './decoder';
import { handover } from './handover';
import { release, type Buffered } from './slot';

export class Decoded {
  current?: Buffered;
  #decoder?: Decoder;
  #cancel?: () => void;

  constructor(
    private graph: Graph,
    private elements: Elements,
    private fetch?: typeof globalThis.fetch
  ) {}

  keep(track: Track | null, next: Track | null) {
    const urls = [];
    if (track) urls.push(this.elements.url(track));
    if (next) urls.push(this.elements.url(next, true));
    this.#decoder?.keep(urls);
    // A queue edit can rule out the pending handover even while playback is paused.
    if (next && !withinDecodeLimit(next)) this.cancelPending();
  }

  cancelPending() {
    this.#decoder?.cancelPending();
  }

  cancel() {
    this.#cancel?.();
    this.#cancel = undefined;
  }

  reset() {
    this.cancel();
    const old = this.current;
    this.current = undefined;
    if (old) release(old);
  }

  has(track: Track) {
    return this.#decoder?.get(this.elements.url(track)) !== undefined;
  }

  /** A seek before replay can reuse the response hint without keeping the entry. */
  transcoded(track: Track) {
    const stream = this.#decoder?.get(this.elements.url(track))?.stream;
    return stream ? stream !== 'original' : undefined;
  }

  cached(track: Track) {
    const entry = this.#decoder?.get(this.elements.url(track));
    if (entry?.buffer && this.graph.running) return this.voice(track, entry);
  }

  ahead(track: Track, refresh: () => void) {
    const decoder = (this.#decoder ??= new Decoder(this.graph.context!, this.fetch));
    const url = this.elements.url(track, true);
    if (!decoder.get(url)) void decoder.load(track, url).then(refresh);
    return decoder.get(url)!;
  }

  voice(track: Track, entry: Entry): Buffered {
    const gain = this.graph.gain();
    const audio = new BufferAudio(
      this.graph.context!,
      entry.buffer!,
      gain,
      entry.trim?.start,
      entry.trim?.length
    );
    return { gain, audio, track, kind: Promise.resolve('original'), offset: 0, retried: false };
  }

  /** Report when the stream is still decoding or switching to the audio clock. */
  prepare(
    track: Track,
    remaining: number,
    level: number,
    ready: (slot: Buffered) => void,
    refresh?: () => void
  ) {
    if (this.#cancel) return 'switching';
    if (this.current || !this.graph.running || remaining <= 3) return false;
    const decoder = (this.#decoder ??= new Decoder(this.graph.context!, this.fetch));
    const url = this.elements.url(track);
    const entry = decoder.get(url);
    if (!entry) {
      const pending = decoder.load(track, url);
      if (refresh)
        void pending.then((buffer) => {
          if (buffer && decoder.get(url)?.promise === pending) refresh();
        });
      return 'pending';
    }
    const old = this.elements.current;
    const buffer = entry.buffer;
    if (buffer === undefined) return 'pending';
    if (!buffer || buffer.duration - old.offset - old.audio.currentTime <= 3) return false;
    const voice = this.voice(track, entry);
    this.#cancel = handover(
      this.graph,
      old,
      voice,
      buffer,
      level,
      () => {
        this.#cancel = undefined;
        this.current = voice;
        ready(voice);
      },
      entry.stream === 'mp3_128' || entry.stream === 'mp3_320'
    );
    return 'switching';
  }
}
