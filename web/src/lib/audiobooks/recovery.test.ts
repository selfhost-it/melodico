import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { toasts } from '../components/toast.svelte';
import { m } from '../paraglide/messages';
import { setup } from './fake-book-player';

beforeEach(() => {
  vi.useFakeTimers();
  vi.stubGlobal('addEventListener', undefined);
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
  toasts.splice(0);
});

const busy = () =>
  Response.json(
    { error: { code: 'transcode_busy' } },
    { status: 503, headers: { 'Retry-After': '5' } }
  );

it.each([2, 3, 4])('keeps book time and resumes a transcode after error %i', async (code) => {
  const { player, media, detail, saves, page, head } = setup(false, 'mp3_320');
  player.play(detail);
  await Promise.resolve();
  media.emit('playing');
  await player.settled();
  media.at(1);
  // A stalled element can report zero before the error.
  media.at(0);
  head.mockRejectedValueOnce(new TypeError()).mockRejectedValueOnce(new TypeError());
  media.fail(code);
  await vi.advanceTimersByTimeAsync(2000);
  expect([player.playing, player.position, media.plays]).toEqual([true, 13345, 1]);
  page.dispatchEvent(new Event('online'));
  await vi.advanceTimersByTimeAsync(0);
  expect(media.src).toMatch(/files\/5\/stream\?.*offset=3.345/);
  media.emit('playing');
  media.at(1);
  player.pause();
  await player.settled();
  expect(saves()).toEqual([
    [12345, false, false],
    [14345, false, true]
  ]);
  expect(toasts).toEqual([]);
});

it('waits after a failed HEAD and respects Retry-After before opening the book', async () => {
  const { player, media, detail, page, head, saves } = setup();
  head.mockRejectedValueOnce(new TypeError()).mockResolvedValueOnce(busy());
  player.play(detail);
  await vi.advanceTimersByTimeAsync(1000);
  page.dispatchEvent(new Event('online'));
  await vi.advanceTimersByTimeAsync(3999);
  expect([player.playing, head.mock.calls.length, media.plays, saves()]).toEqual([true, 2, 0, []]);
  await vi.advanceTimersByTimeAsync(1);
  expect(media.plays).toBe(1);
  expect(media.currentTime).toBe(12.345);
  media.emit('playing');
  await player.settled();
  expect(saves()).toEqual([[12345, false, false]]);
});

it('also honors Retry-After on the HEAD itself', async () => {
  const { player, media, detail, page, head } = setup();
  head.mockResolvedValueOnce(busy());
  player.play(detail);
  await vi.advanceTimersByTimeAsync(1000);
  page.dispatchEvent(new Event('online'));
  await vi.advanceTimersByTimeAsync(3999);
  expect(head).toHaveBeenCalledOnce();
  await vi.advanceTimersByTimeAsync(1);
  expect(media.currentTime).toBe(12.345);
});

it('notices a silent stream and ignores the old clock until the seek completes', async () => {
  const { player, detail, media, head } = setup();
  player.play(detail, 0);
  media.emit('playing');
  media.at(4);
  await vi.advanceTimersByTimeAsync(9999);
  expect(head).not.toHaveBeenCalled();
  await vi.advanceTimersByTimeAsync(1);
  expect([media.plays, media.currentTime]).toEqual([2, 4]);
  media.emit('playing');
  media.at(0);
  expect(player.position).toBe(4000);
});

it.each(['pause', 'seek', 'stop'] as const)('a %s cancels a busy book', async (action) => {
  const { player, media, detail, page, head } = setup();
  player.play(detail, 0);
  head.mockResolvedValueOnce(busy());
  media.fail(4);
  await vi.advanceTimersByTimeAsync(1000);
  if (action === 'seek') player.seek(5000);
  else await player[action]();
  page.dispatchEvent(new Event('online'));
  await vi.advanceTimersByTimeAsync(5000);
  expect(media.plays).toBe(action === 'seek' ? 2 : 1);
  expect(player.playing).toBe(action === 'seek');
  expect(toasts).toEqual([]);
});

it.each(['missing', 'unsupported'])(
  'reports the %s book without losing progress',
  async (reason) => {
    const { player, media, detail, head, remote } = setup();
    player.play(detail);
    await Promise.resolve();
    media.emit('playing');
    media.at(14);
    if (reason === 'missing')
      head.mockResolvedValueOnce(Response.json({ error: { code: 'not_found' } }, { status: 404 }));
    media.fail(4);
    await vi.advanceTimersByTimeAsync(0);
    if (reason === 'unsupported') {
      expect(media.plays).toBe(2);
      media.fail(4);
      await vi.advanceTimersByTimeAsync(0);
    }
    await player.settled();
    expect(player.playing).toBe(false);
    expect(remote.position_ms).toBe(14000);
    expect(toasts.map((t) => t.message)).toEqual([m.book_failed()]);
  }
);
