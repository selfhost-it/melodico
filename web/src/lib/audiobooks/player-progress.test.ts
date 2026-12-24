import { afterEach, expect, it, onTestFinished, vi } from 'vitest';
import { FakeAudio } from '../player/fake-audio';
import { fakeBook } from './fake-book';
import { setup } from './fake-book-player';
import { BookPlayer, connectBook } from './player.svelte';

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

it('keeps book time across internal chapters, saves every 15s, on pause and dirty pagehide only', async () => {
  vi.useFakeTimers();
  const { player, detail, media, save } = setup();
  player.flush(true);
  player.play(detail, 0);
  media.emit('playing');
  media.at(10);
  expect(player.chapter?.idx).toBe(1);
  expect(media.plays).toBe(1);
  await vi.advanceTimersByTimeAsync(15000);
  expect(save).toHaveBeenCalledWith(3, 10000, false, expect.any(AbortSignal));
  media.at(12);
  player.flush(true);
  expect(save).toHaveBeenCalledWith(3, 12000, true, expect.any(AbortSignal));
  media.at(13);
  player.pause();
  await vi.advanceTimersByTimeAsync(30000);
  player.flush(true);
  await player.stop();
  expect(save).toHaveBeenCalledTimes(3);
  expect(save).toHaveBeenLastCalledWith(3, 13000, false, expect.any(AbortSignal));
});

it('drops a late HEAD after pause without writing an unplayed position', async () => {
  const { player, detail, media, save } = setup();
  player.play(detail);
  player.pause();
  await player.stop();
  expect(media.plays).toBe(0);
  expect(save).not.toHaveBeenCalled();
});

it('sends a queued pause on pagehide even after release, and never replays an older seek', async () => {
  const { player, detail, media, save } = setup();
  const gate = Promise.withResolvers<void>();
  save.mockImplementationOnce(async () => {
    await gate.promise;
    return detail.book.progress!;
  });
  player.play(detail, 0);
  media.emit('playing');
  media.at(2);
  player.flush();
  await Promise.resolve();
  expect(save).toHaveBeenCalledWith(3, 2000, false, expect.any(AbortSignal));
  media.at(3);
  player.pause();
  player.move('next');
  void player.stop();
  player.flush(true);
  expect(save).toHaveBeenLastCalledWith(3, 10000, true, expect.any(AbortSignal));
  gate.resolve();
  await player.settled();
  player.flush(true);
  expect(save).toHaveBeenCalledTimes(2);
});

it('flushes advancing audio when hidden and avoids a duplicate on pagehide', async () => {
  const page = new EventTarget();
  const doc = Object.assign(new EventTarget(), { visibilityState: 'visible' });
  vi.stubGlobal('document', doc);
  vi.stubGlobal('addEventListener', page.addEventListener.bind(page));
  vi.stubGlobal('removeEventListener', page.removeEventListener.bind(page));
  const { player, detail, media, save } = setup();
  const music = { playing: false, pause: vi.fn(), engine: { volume: 1, muted: false } };
  const disconnect = connectBook(music, { stop: vi.fn(), expanded: false }, player);
  try {
    player.play(detail, 0);
    media.emit('playing');
    media.at(1.25);
    doc.dispatchEvent(new Event('visibilitychange'));
    expect(save).not.toHaveBeenCalled();
    doc.visibilityState = 'hidden';
    doc.dispatchEvent(new Event('visibilitychange'));
    expect(save).toHaveBeenCalledWith(3, 1250, true, expect.any(AbortSignal));
    page.dispatchEvent(new Event('pagehide'));
    await player.settled();
    expect(save).toHaveBeenCalledTimes(1);
  } finally {
    disconnect();
  }
});

it('saves the chosen chapter start once playback succeeds', async () => {
  const { player, media, detail, save } = setup();
  player.play(detail, 0);
  player.play(detail, detail.chapters[1].start_ms);
  await Promise.resolve();
  expect(save).not.toHaveBeenCalled();
  media.emit('playing');
  media.emit('playing');
  await player.settled();
  expect(save).toHaveBeenCalledTimes(1);
  expect(save).toHaveBeenCalledWith(3, 10000, false, expect.any(AbortSignal));
  await player.stop();
});

it('resets after in-flight writes and drops queued progress even on pagehide', async () => {
  const media = new FakeAudio();
  const slow = Promise.withResolvers<Response>();
  const fetch = vi
    .fn()
    .mockReturnValueOnce(slow.promise)
    .mockResolvedValue(new Response(null, { status: 204 }));
  vi.stubGlobal('fetch', fetch);
  const player = new BookPlayer(() => media as unknown as HTMLAudioElement);
  onTestFinished(() => player.disconnect());
  player.play(fakeBook(), 0);
  media.emit('playing');
  media.at(1);
  player.flush();
  await Promise.resolve();
  media.at(2);
  player.flush();
  media.at(3);
  player.mark(3, null);
  expect(player.detail).toBeNull();
  expect(player.playing).toBe(false);
  player.flush(true);
  expect(fetch).toHaveBeenCalledOnce();
  slow.resolve(Response.json({ position_ms: 1000 }));
  await player.settled();
  player.flush(true);
  await player.stop();
  expect(fetch.mock.calls.map(([url, init]) => [url, init.method])).toEqual([
    ['/api/audiobooks/3/progress', 'PUT'],
    ['/api/audiobooks/3/progress', 'DELETE']
  ]);
});
