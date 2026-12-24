import { onTestFinished, vi } from 'vitest';
import { FakeAudio } from '../player/fake-audio';
import { fakeBook } from './fake-book';
import { BookPlayer } from './player.svelte';

export function setup(single = true, kind = 'original') {
  const media = new FakeAudio();
  const detail = fakeBook(single);
  const remote = { ...detail.book.progress! };
  const save = vi.fn(async (_id: number, position: number) => {
    remote.position_ms = position;
    return remote;
  });
  vi.stubGlobal('fetch', async () =>
    Response.json({ ...detail, book: { ...detail.book, progress: remote } })
  );
  const head = vi.fn(async () => new Response(null, { headers: { 'X-Melodico-Stream': kind } }));
  const player = new BookPlayer(() => media as unknown as HTMLAudioElement, save, head);
  onTestFinished(() => player.disconnect());
  return { media, save, player, detail, remote };
}
