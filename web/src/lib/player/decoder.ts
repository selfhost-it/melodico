import type { Track } from './engine.svelte';
import { mp3Info, trimOf, type Trim } from './trim';
const MAX_BYTES = 256 * 1024 * 1024;

/** Both sides of a scheduled transition must fit the decoder's duration limit. */
export function withinDecodeLimit(track: Track) {
  return track.duration_ms <= 600_000;
}

export type Entry = {
  trim?: Trim;
  abort: AbortController;
  promise: Promise<AudioBuffer | null>;
  buffer?: AudioBuffer | null;
  stream?: string | null;
  duration?: number;
};

/** One decoder request beside the playing element. The URL includes the selected quality. */
export class Decoder {
  #entries = new Map<string, Entry>();
  #tail: Promise<unknown> = Promise.resolve();
  constructor(
    private context: AudioContext,
    private fetch: typeof globalThis.fetch = globalThis.fetch.bind(globalThis)
  ) {}
  keep(urls: string[]) {
    for (const [url, entry] of this.#entries)
      if (!urls.includes(url)) {
        entry.abort.abort();
        this.#entries.delete(url);
      }
  }
  /** A streaming fallback needs the second server slot for the spare element. */
  cancelPending() {
    for (const [url, entry] of this.#entries) {
      if (entry.buffer !== undefined) continue;
      entry.abort.abort();
      this.#entries.delete(url);
    }
  }
  get(url: string) {
    return this.#entries.get(url);
  }
  load(track: Track, url: string) {
    const known = this.get(url);
    if (known) return known.promise;
    const entry: Entry = {
      abort: new AbortController(),
      promise: this.#tail
        .then(async () => {
          if (entry.abort.signal.aborted || !withinDecodeLimit(track)) return null;
          try {
            const response = await this.fetch(url, { signal: entry.abort.signal });
            if (
              !response.ok ||
              Number(response.headers.get('Content-Length')) > MAX_BYTES ||
              !response.body
            ) {
              entry.abort.abort();
              return null;
            }
            entry.stream = response.headers.get('X-Melodico-Stream');
            entry.duration = Number(response.headers.get('X-Melodico-Duration'));
            const bytes = await readEncoded(response.body, entry.abort);
            if (!bytes || entry.abort.signal.aborted) return null;
            const info = mp3Info(new Uint8Array(bytes));
            const buffer = await this.context.decodeAudioData(bytes);
            entry.trim = trimOf(info, entry, buffer.duration);
            return entry.abort.signal.aborted ? null : buffer;
          } catch {
            return null;
          }
        })
        .then((buffer) => (entry.buffer = buffer))
    };
    this.#entries.set(url, entry);
    this.#tail = entry.promise.then(() => {});
    return entry.promise;
  }
}

/** Count streamed bytes even for missing or incorrect length headers. The
 * request queue must also advance when cancellation interrupts a stalled read. */
async function readEncoded(body: ReadableStream<Uint8Array<ArrayBuffer>>, abort: AbortController) {
  const reader = body.getReader();
  const cancel = () => void reader.cancel().catch(() => {});
  if (abort.signal.aborted) cancel();
  else abort.signal.addEventListener('abort', cancel, { once: true });
  const chunks: Uint8Array<ArrayBuffer>[] = [];
  let size = 0;
  try {
    while (!abort.signal.aborted) {
      const { done, value } = await reader.read();
      if (done) break;
      size += value.length;
      if (size > MAX_BYTES) {
        abort.abort();
        return null;
      }
      chunks.push(value);
    }
  } finally {
    abort.signal.removeEventListener('abort', cancel);
    reader.releaseLock();
  }
  if (abort.signal.aborted) return null;
  // No references to the original chunks while the browser copies to a contiguous buffer.
  const blob = new Blob(chunks);
  chunks.length = 0;
  return blob.arrayBuffer();
}
