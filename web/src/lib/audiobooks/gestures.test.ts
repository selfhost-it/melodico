import { afterEach, expect, it, vi } from 'vitest';
import { ApiError } from '../api/errors';
import { toasts } from '../components/toast.svelte';
import { m } from '../paraglide/messages';
import { setup } from './fake-book-player';

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
  toasts.splice(0);
});

/** A book played from its second chapter, with two seconds still to save. */
async function heard() {
  vi.useFakeTimers();
  const book = setup();
  book.player.play(book.detail, 10000);
  await Promise.resolve();
  book.media.emit('playing');
  await book.player.settled();
  expect(book.saves()).toEqual([[10000, false, false]]);
  book.media.at(12);
  // The download still advances during the 15 s between saves.
  setTimeout(() => book.media.emit('progress'), 8000);
  return book;
}

// The rows of the table in docs/streaming.md, "Audiobook playback".
it.each<[string, (book: Awaited<ReturnType<typeof heard>>) => unknown, number, boolean]>([
  ['15 seconds of playback', () => vi.advanceTimersByTimeAsync(15000), 12000, true],
  ['the page hidden or closed', ({ player }) => player.flush(true), 12000, true],
  ['a pause', ({ player }) => player.pause(), 12000, true],
  [
    'a pause of the browser',
    ({ media }) => {
      media.pause();
      media.emit('pause');
    },
    12000,
    true
  ],
  ['another source', ({ player }) => player.stop(), 12000, true],
  ['the end of the book', ({ media }) => media.emit('ended'), 20000, true],
  ['a jump back', ({ player }) => player.seek(1000), 1000, false],
  ['a chapter', ({ player, detail }) => player.play(detail, 10000), 10000, false],
  ['a restart', ({ player, detail }) => player.play(detail, 0), 0, false]
])('saves once after %s', async (_, act, at, automatic) => {
  const book = await heard();
  await act(book);
  await Promise.resolve();
  book.media.emit('playing');
  await book.player.settled();
  const saved = book.saves().slice(1);
  expect(saved.map(([position, , own]) => [position, own])).toEqual([[at, automatic]]);
});

it('saves nothing while idle, then a jump and a resume as choices', async () => {
  const { player, media, saves } = await heard();
  player.pause();
  await player.settled();
  player.flush(true);
  await vi.advanceTimersByTimeAsync(3_600_000);
  expect(saves().slice(1)).toEqual([[12000, false, true]]);
  player.seek(3000);
  await player.settled();
  await player.resume();
  media.emit('playing');
  await player.settled();
  expect(saves().slice(2)).toEqual([
    [3000, false, false],
    [3000, false, false]
  ]);
});

it('a lost answer to Play does not turn a pause into a choice', async () => {
  const { player, detail, media, save, saves } = setup();
  save.mockRejectedValueOnce(new TypeError('offline'));
  player.play(detail, 0);
  media.emit('playing');
  await player.settled();
  media.at(5);
  player.pause();
  await player.settled();
  expect(saves()).toEqual([
    [0, false, false],
    [5000, false, true]
  ]);
});

it.each(['plays', 'fails'])('a queued pause stays automatic as a chapter %s', async (result) => {
  const { player, media, detail, save, saves, remote } = await heard();
  const slow = Promise.withResolvers<typeof remote>();
  save.mockReturnValueOnce(slow.promise).mockResolvedValueOnce(undefined);
  await vi.advanceTimersByTimeAsync(15000);
  media.at(13);
  player.pause();
  // The phone now has the book. Play a chapter while the pause still waits behind the timer.
  player.play(detail, 1000);
  slow.resolve(remote);
  await player.settled();
  expect(saves()[2]).toEqual([13000, false, true]);
  if (result === 'plays') media.emit('playing');
  else media.fail(2);
  await player.settled();
  expect(saves().slice(3)).toEqual(result === 'plays' ? [[1000, false, false]] : []);
});

it('pauses when the book went on elsewhere, saves nothing and resumes from there', async () => {
  const { player, media, save, saves, remote } = await heard();
  save.mockResolvedValueOnce(undefined);
  await vi.advanceTimersByTimeAsync(15000);
  expect(player.playing).toBe(false);
  expect(toasts.map((t) => t.message)).toEqual([m.book_elsewhere()]);
  player.flush(true);
  await vi.advanceTimersByTimeAsync(60_000);
  expect(saves().slice(1)).toEqual([[12000, false, true]]);
  remote.position_ms = 17000;
  await player.resume();
  media.emit('playing');
  await player.settled();
  expect([player.position, player.playing]).toEqual([17000, true]);
  expect(saves().slice(2)).toEqual([[17000, false, false]]);
});

it('does not send Play again when hidden while its answer is pending', async () => {
  const { player, media, detail, save, saves, remote } = setup();
  const answer = Promise.withResolvers<typeof remote>();
  save.mockReturnValueOnce(answer.promise).mockResolvedValueOnce(undefined);
  player.play(detail, 0);
  media.emit('playing');
  await Promise.resolve();
  media.at(2);
  player.flush(true);
  // The automatic save can overtake Play and be refused before the choice arrives.
  await Promise.resolve();
  expect(player.playing).toBe(true);
  answer.resolve(remote);
  await player.settled();
  expect(saves()).toEqual([
    [0, false, false],
    [2000, true, true]
  ]);
  expect(player.playing).toBe(true);
  expect(toasts).toEqual([]);
});

it('a late refusal of a save that overtook Play leaves the book playing', async () => {
  const { player, media, detail, save, remote } = setup();
  const play = Promise.withResolvers<typeof remote>();
  const hide = Promise.withResolvers<undefined>();
  save.mockReturnValueOnce(play.promise).mockReturnValueOnce(hide.promise);
  player.play(detail, 0);
  media.emit('playing');
  const played = player.settled();
  await Promise.resolve();
  media.at(2);
  player.flush(true);
  // The server received the automatic request first but its refusal gets here last.
  play.resolve(remote);
  await played;
  hide.resolve(undefined);
  await player.settled();
  expect(player.playing).toBe(true);
  expect(toasts).toEqual([]);
});

it.each(['Play', 'pause'])('retries an overtaking pause when %s answers first', async (first) => {
  const { player, media, detail, save, saves, remote } = setup();
  const play = Promise.withResolvers<typeof remote>();
  const pause = Promise.withResolvers<undefined>();
  save.mockReturnValueOnce(play.promise).mockReturnValueOnce(pause.promise);
  player.play(detail, 0);
  media.emit('playing');
  const played = player.settled();
  await Promise.resolve();
  media.at(5);
  player.pause();
  player.flush(true);
  remote.position_ms = 0;
  if (first === 'Play') {
    play.resolve(remote);
    await played;
    pause.resolve(undefined);
  } else {
    pause.resolve(undefined);
    await Promise.resolve();
    play.resolve(remote);
  }
  await player.settled();
  await player.resume();
  expect(saves()).toEqual([
    [0, false, false],
    [5000, true, true],
    [5000, false, true]
  ]);
  expect(player.position).toBe(5000);
});

it('plays on from a point chosen before the server ignored an older save', async () => {
  const { player, media, save, saves } = await heard();
  const answer = Promise.withResolvers<undefined>();
  save.mockReturnValueOnce(answer.promise);
  await vi.advanceTimersByTimeAsync(15000);
  player.seek(1000);
  answer.resolve(undefined);
  await player.settled();
  media.emit('playing');
  await player.settled();
  expect(player.playing).toBe(true);
  expect(saves().slice(2)).toEqual([[1000, false, false]]);
});

it('does not pause a jump delivered on pagehide before an old refusal', async () => {
  const { player, media, save, saves } = await heard();
  const answer = Promise.withResolvers<undefined>();
  save.mockReturnValueOnce(answer.promise);
  await vi.advanceTimersByTimeAsync(15000);
  player.seek(1000);
  media.emit('playing');
  player.flush(true);
  await Promise.resolve();
  answer.resolve(undefined);
  await player.settled();
  expect(saves().slice(2)).toEqual([[1000, true, false]]);
  expect(player.playing).toBe(true);
});

it.each([
  ['the network', new TypeError('offline'), 3],
  ['the server', new ApiError(503, 'unavailable', ''), 3],
  ['a refusal', new ApiError(404, 'not_found', ''), 1]
])('retries a failed pause after an error of %s, with one message', async (_, error, times) => {
  const { player, save, saves } = await heard();
  save.mockRejectedValueOnce(error).mockRejectedValueOnce(error);
  player.pause();
  await player.settled();
  expect(toasts.map((t) => t.message)).toEqual([m.book_save_failed()]);
  // Past the 6 s of the first message.
  await vi.advanceTimersByTimeAsync(16000);
  expect(toasts).toEqual([]);
  await vi.advanceTimersByTimeAsync(60_000);
  expect(saves().slice(1)).toEqual(Array(times).fill([12000, false, true]));
});

it('saves a failed pause before Play reads the position', async () => {
  const { player, save } = await heard();
  save.mockRejectedValueOnce(new TypeError('offline'));
  player.pause();
  await player.settled();
  await player.resume();
  expect([player.position, player.playing]).toEqual([12000, true]);
});

it('reports when Play cannot save a failed pause on retry', async () => {
  const { player, save, saves } = await heard();
  const error = new TypeError('offline');
  save.mockRejectedValueOnce(error).mockRejectedValueOnce(error);
  player.pause();
  await player.settled();
  expect(toasts.map((t) => t.message)).toEqual([m.book_save_failed()]);
  // Play after the first message has gone, before the next automatic retry.
  await vi.advanceTimersByTimeAsync(7000);
  expect(toasts).toEqual([]);
  await player.resume();
  expect(saves().slice(1)).toEqual([
    [12000, false, true],
    [12000, false, true]
  ]);
  expect([player.position, player.playing]).toEqual([12000, false]);
  expect(toasts.map((t) => t.message)).toEqual([m.book_failed()]);
});

it('retries a pause that fails while Play waits for its answer', async () => {
  const { player, save, saves } = await heard();
  const pause = Promise.withResolvers<undefined>();
  save.mockReturnValueOnce(pause.promise);
  player.pause();
  await Promise.resolve();
  const resumed = player.resume();
  pause.reject(new TypeError('offline'));
  await resumed;
  expect(saves().slice(1)).toEqual([
    [12000, false, true],
    [12000, false, true]
  ]);
  expect([player.position, player.playing]).toEqual([12000, true]);
});

it.each([
  ['at its end', 20000, false],
  ['near its end', 17000, true]
])('keeps a book finished %s on another device finished', async (_, position_ms, playing) => {
  const { player, remote, saves } = await heard();
  player.pause();
  await player.settled();
  Object.assign(remote, { position_ms, finished: true });
  await player.resume();
  expect([player.position, player.playing]).toEqual([position_ms, playing]);
  if (playing) return;
  player.flush(true);
  expect(saves()).toHaveLength(2);
  // The book shows as finished now: Play starts it over.
  await player.resume();
  expect([player.position, player.playing]).toEqual([0, true]);
});
it('starts a book finished here over, also if a scan has made it longer', async () => {
  const { player, media, detail } = await heard();
  media.emit('ended');
  await player.settled();
  const progress = { ...detail.book.progress!, position_ms: 30000, finished: true };
  const book = { ...detail.book, duration_ms: 30000, progress };
  vi.stubGlobal('fetch', async () => Response.json({ ...detail, book }));
  await player.resume();
  expect([player.position, player.playing]).toEqual([0, true]);
});
