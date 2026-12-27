import { afterEach, expect, it, onTestFinished, vi } from 'vitest';
import { toasts } from '../components/toast.svelte';
import { m } from '../paraglide/messages';
import { FakeAudio } from '../player/fake-audio';
import { fakeBook } from './fake-book';
import { setup } from './fake-book-player';
import { UNDO_MS } from './playback.svelte';
import { BookPlayer, connectBook } from './player.svelte';

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
  toasts.splice(0);
});

it('keeps book time across internal chapters, saves every 15s, on pause and dirty pagehide only', async () => {
  vi.useFakeTimers();
  const { player, detail, media, saves } = setup();
  player.flush(true);
  player.play(detail, 0);
  media.emit('playing');
  await player.settled();
  // Keep the stream moving between saves. Ten seconds of silence would start recovery.
  media.at(5);
  await vi.advanceTimersByTimeAsync(7500);
  media.at(10);
  expect(player.chapter?.idx).toBe(1);
  expect(media.plays).toBe(1);
  await vi.advanceTimersByTimeAsync(7500);
  expect(saves()).toEqual([
    [0, false, false],
    [10000, false, true]
  ]);
  media.at(12);
  player.flush(true);
  expect(saves()[2]).toEqual([12000, true, true]);
  media.at(13);
  player.pause();
  await vi.advanceTimersByTimeAsync(30000);
  player.flush(true);
  await player.stop();
  expect(saves().slice(3)).toEqual([[13000, false, true]]);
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
  const { player, detail, media, save, saves } = setup();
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
  expect(saves()).toEqual([[2000, false, false]]);
  media.at(3);
  player.pause();
  player.move('next');
  void player.stop();
  player.flush(true);
  expect(saves()[1]).toEqual([10000, true, false]);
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
  const { player, detail, media, save, saves } = setup();
  const music = { playing: false, turns: 0, pause: vi.fn(), engine: { volume: 1, muted: false } };
  const disconnect = connectBook(music, { stop: vi.fn(), expanded: false }, player);
  try {
    player.play(detail, 0);
    media.emit('playing');
    media.at(1.25);
    doc.dispatchEvent(new Event('visibilitychange'));
    expect(save).not.toHaveBeenCalled();
    doc.visibilityState = 'hidden';
    doc.dispatchEvent(new Event('visibilitychange'));
    page.dispatchEvent(new Event('pagehide'));
    await player.settled();
    expect(saves()).toEqual([[1250, true, false]]);
  } finally {
    disconnect();
  }
});

it('keeps the last position of a stream cut by the server, not the end of the book', async () => {
  const { player, detail, media, save } = setup();
  player.play(detail, 0);
  media.emit('playing');
  media.at(12);
  // WebKit puts a failed element back at 0.
  media.currentTime = 0;
  media.fail(2);
  expect(player.playing).toBe(true);
  player.pause();
  await player.settled();
  expect(player.position).toBe(12000);
  expect(save.mock.calls.map(([, position]) => position)).toEqual([12000]);
});

it('saves the chosen chapter start once playback succeeds', async () => {
  const { player, media, detail, saves } = setup();
  player.play(detail, 0);
  player.play(detail, detail.chapters[1].start_ms);
  await Promise.resolve();
  expect(saves()).toEqual([]);
  media.emit('playing');
  media.emit('playing');
  await player.stop();
  expect(saves()).toEqual([[10000, false, false]]);
});

/** A book that lost files: a place in them reads as the end of what is left, finished or not. */
function setupShort(finished = false) {
  const { player, media, detail, remote, save } = setup();
  const end = detail.book.duration_ms;
  Object.assign(remote, { position_ms: end, finished });
  const short = { ...detail, book: { ...detail.book, progress: { ...remote } } };
  return { player, media, short, end, saved: () => save.mock.calls.map(([, at]) => at) };
}

it('keeps a place in missing files until another point is chosen', async () => {
  vi.useFakeTimers();
  const { player, media, short, end, saved } = setupShort();
  player.onstart = vi.fn();
  await player.load(3);
  player.play(short, end);
  expect(player.onstart).not.toHaveBeenCalled();
  expect(toasts.map((t) => t.message)).toEqual([m.book_place_missing(), m.book_place_missing()]);
  // The undo of a chapter, also of one chosen while the book is open.
  for (const { start_ms } of short.chapters) {
    player.play(short, start_ms);
    // The second one plays only after the answer to its HEAD request.
    await Promise.resolve();
    media.emit('playing');
    media.at(start_ms / 1000 + 1);
  }
  player.play(short, end);
  expect(player.detail).toBeNull();
  await player.stop();
  player.flush(true);
  // Another chapter while the first undo would still be there: the new one has its own time.
  await vi.advanceTimersByTimeAsync(2000);
  player.play(short, 0);
  media.emit('playing');
  media.at(2);
  await vi.advanceTimersByTimeAsync(UNDO_MS);
  expect(saved()).toEqual([]);
  await vi.advanceTimersByTimeAsync(1000);
  expect(saved()).toEqual([2000]);
});

it.each([
  ['a pause', (player: BookPlayer) => player.pause()],
  ['the page hidden', (player: BookPlayer) => player.flush(true)],
  ['another source', (player: BookPlayer) => void player.stop()]
])('undoes a chapter chosen from the end after %s as if nothing was heard', async (_, leave) => {
  for (const finished of [false, true]) {
    const { player, media, short, end, saved } = setupShort(finished);
    // The second time a finished book is still open, at its end.
    for (let jumps = 0; jumps < 2; jumps++) {
      player.play(short, 0);
      media.emit('playing');
      media.at(2.5);
      leave(player);
      await player.settled();
      player.play(short, end);
      await player.settled();
    }
    // The end of a finished book is saved again: the server keeps a place past it.
    expect(saved()).toEqual(finished ? [end, end] : []);
  }
});

it('resumes a chapter chosen from the end before its undo is gone, and saves it after', async () => {
  vi.useFakeTimers();
  const { player, media, short, saved } = setupShort();
  player.play(short, 0);
  media.emit('playing');
  media.at(2);
  player.pause();
  // The server still answers with the end.
  await player.resume();
  expect(player.playing).toBe(true);
  expect(player.position).toBe(2000);
  player.pause();
  expect(saved()).toEqual([]);
  await vi.advanceTimersByTimeAsync(UNDO_MS + 1000);
  expect(saved()).toEqual([2000]);
});

it('saves a chapter chosen while a finished book is heard again', async () => {
  vi.useFakeTimers();
  const { player, media, short, saved } = setupShort(true);
  player.play(short);
  media.emit('playing');
  media.at(4);
  await vi.advanceTimersByTimeAsync(7500);
  media.at(8);
  await vi.advanceTimersByTimeAsync(7500);
  // The chapters in the player come with the detail read at Play, whose place is the end.
  player.play(player.detail!, 10000);
  await Promise.resolve();
  media.emit('playing');
  await player.settled();
  media.at(13);
  await player.stop();
  expect(saved()).toEqual([0, 8000, 10000, 13000]);
});

it('starts a finished book over at once when a chapter ends it before the undo is gone', async () => {
  const { player, media, short, saved } = setupShort(true);
  player.play(short, 10000);
  await Promise.resolve();
  media.emit('playing');
  media.emit('ended');
  expect(player.playing).toBe(false);
  await player.resume();
  expect([player.position, player.playing]).toEqual([0, true]);
  media.emit('playing');
  await player.settled();
  expect(saved()).toEqual([0]);
});

it('plays on when a bookmark is in missing files', async () => {
  const { player, media, detail, save } = setup();
  player.play(detail);
  await Promise.resolve();
  media.emit('playing');
  media.at(13);
  player.play(detail, detail.book.duration_ms);
  expect(player.playing).toBe(true);
  await player.stop();
  expect(save.mock.calls.map(([, position]) => position)).toEqual([13000]);
});

it.each([
  ['a chapter inside a file', true, 12000, { id: 4, position_ms: 12000 }],
  ['the start of a file', false, 10000, { id: 5, position_ms: 0 }],
  ['the end of the book', false, 20000, { id: 5, position_ms: 10000 }]
])('saves the point in the file too: %s', async (_, single, at, file) => {
  const { player, detail, save } = setup(single);
  player.play(detail, 0);
  player.pause();
  player.seek(at);
  await player.settled();
  expect(save.mock.calls.map(([, position, , , details]) => [position, details])).toEqual([
    [at, { automatic: false, file }]
  ]);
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
