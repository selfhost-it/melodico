import { onTestFinished, vi } from 'vitest';
import { FakeAudio } from '../player/fake-audio';
import type { saveProgress } from './api';
import { fakeBook } from './fake-book';
import { BookPlayer } from './player.svelte';

export function setup(single = true, kind = 'original') {
  const media = new FakeAudio();
  const detail = fakeBook(single);
  const remote = { ...detail.book.progress! };
  const save = vi.fn<typeof saveProgress>(async (_id, position) => {
    remote.position_ms = position;
    // As on the server, only a save at the end finishes a short book.
    remote.finished = position === detail.book.duration_ms;
    return remote;
  });
  /** The position of each save, whether the page was leaving, and whether it saved on its own. */
  const saves = () =>
    save.mock.calls.map(([, at, leaving, , details]) => [at, leaving, details?.automatic]);
  vi.stubGlobal('fetch', async () =>
    Response.json({ ...detail, book: { ...detail.book, progress: remote } })
  );
  const page = new EventTarget();
  if (!globalThis.addEventListener)
    vi.stubGlobal('addEventListener', page.addEventListener.bind(page));
  const head = vi.fn<typeof fetch>(
    async () => new Response(null, { headers: { 'X-Melodico-Stream': kind } })
  );
  const player = new BookPlayer(() => media as unknown as HTMLAudioElement, save, head);
  onTestFinished(() => player.disconnect());
  return { media, save, saves, player, detail, remote, page, head };
}
