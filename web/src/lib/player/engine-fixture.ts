import { vi } from 'vitest';
import { toasts } from '../components/toast.svelte';
import { AudioEngine, type EngineOptions, type Track } from './engine.svelte';
import { FakeAudio } from './fake-audio';

export const first: Track = { id: 7, duration_ms: 200_000 };
export const second: Track = { id: 8, duration_ms: 90_000 };

/** Lets the HEAD request and what follows it end. */
export const settle = () => new Promise((resolve) => setTimeout(resolve));

/** A HEAD request that answers `mp3_320` only when the test calls `answer`. */
export function slowHead(): { fetch: typeof fetch; answer: () => void } {
  const head = { answer: () => {} };
  const fetch = () =>
    new Promise<Response>((resolve) => {
      head.answer = () =>
        resolve(new Response(null, { headers: { 'X-Melodico-Stream': 'mp3_320' } }));
    });
  return { fetch, answer: () => head.answer() };
}

/** Fresh elements, simulated server, queue and storage for a single test. */
export function fixture() {
  toasts.splice(0);
  const audios: FakeAudio[] = [];
  const advanced: (Track | null)[] = [];
  const stored = new Map<string, string>();
  const heads: string[] = [];
  /** X-Melodico-Stream returned by HEAD. A null value simulates a failed request. */
  const server: { kind: string | null } = { kind: 'original' };
  /** The window: the browser tells it that the network is back. */
  const page = new EventTarget();
  vi.stubGlobal('addEventListener', page.addEventListener.bind(page));

  /** An engine on simulated audio elements: audios[0] is the first current one, audios[1] the spare. */
  function engine(options: EngineOptions = {}, opus?: string[]): AudioEngine {
    return new AudioEngine({
      create: () => {
        const audio = new FakeAudio(opus);
        audios.push(audio);
        return audio as unknown as HTMLAudioElement;
      },
      storage: {
        getItem: (key) => stored.get(key) ?? null,
        setItem: (key, value) => void stored.set(key, value)
      },
      onadvance: (track) => advanced.push(track),
      fetch: async (input, init) => {
        heads.push(`${init?.method} ${input}`);
        if (server.kind === null) throw new TypeError('offline');
        return new Response(null, { headers: { 'X-Melodico-Stream': server.kind } });
      },
      ...options
    });
  }

  return { engine, audios, advanced, stored, heads, server, page };
}
