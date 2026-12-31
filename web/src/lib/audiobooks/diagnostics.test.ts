import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { connectMeter } from '../diagnostics/active';
import { PlaybackMeter } from '../diagnostics/meter';
import { setup } from './fake-book-player';

let meter: PlaybackMeter;
beforeEach(() => {
  vi.useFakeTimers();
  meter = new PlaybackMeter(() => Date.now() / 1000);
  connectMeter(() => meter);
  setInterval(() => meter.sample(), 250);
});

afterEach(() => {
  connectMeter();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

it.each([1, 1.5])('separates chapters, files and a bookmark at %sx', async (speed) => {
  const { player, media, detail, head } = setup();
  detail.book.duration_ms = 30000;
  detail.chapters.push({
    ...detail.chapters[0],
    idx: 2,
    start_ms: 20000,
    end_ms: 30000,
    file_id: 5
  });
  player.setSpeed(speed, detail.book);
  player.play(detail, 9500);
  await Promise.resolve();
  media.emit('playing');
  media.at(9.5 + 0.25 * speed);
  vi.advanceTimersByTime(250);
  media.at(9.5 + 0.5 * speed);
  vi.advanceTimersByTime(250);
  expect(meter.audiobook.chapter_transition_seconds).toEqual({ count: 1, sum: 0.25 });
  expect(meter.audiobook.resume_error_seconds).toEqual({ count: 1, sum: 0 });
  expect(media.plays).toBe(1);
  expect(head).toHaveBeenCalledOnce();
  media.emit('ended');
  vi.advanceTimersByTime(500);
  media.emit('playing');
  media.at(0.25 * speed);
  vi.advanceTimersByTime(250);
  expect(meter.audiobook).toMatchObject({
    source_opens: 2,
    file_changes: 1,
    file_transition_seconds: { sum: 0.75 }
  });
  expect(meter.media.audiobook.rebuffer_events).toBe(0);
});

it('corrects for a transcode offset, saves before close and uses the refreshed position', async () => {
  const { player, detail, media, remote, saves } = setup(false, 'mp3_320');
  player.play(detail);
  await Promise.resolve();
  media.emit('playing');
  media.at(0.375);
  vi.advanceTimersByTime(250);
  expect(meter.audiobook.resume_error_seconds.sum).toBeCloseTo(0.125);
  player.flush(true);
  await player.settled();
  expect(saves().at(-1)?.slice(0, 2)).toEqual([12720, true]);
  player.pause();
  await player.settled();
  // A rescan changed the first file. A second device has advanced in the next.
  detail.chapters[1].start_ms = 11000;
  remote.position_ms = 15789;
  await player.resume();
  await Promise.resolve();
  expect(media.src).toContain('offset=4.789');
  media.emit('playing');
  media.at(0.25);
  vi.advanceTimersByTime(250);
  expect(meter.media.audiobook.resume_start_seconds.count).toBe(2);
  expect(meter.audiobook.resume_error_seconds.sum).toBeCloseTo(0.125);
});

it('classifies retries and failures without adding another book start', async () => {
  const { player, media, detail, head } = setup();
  player.play(detail, 0);
  media.emit('playing');
  media.at(4);
  vi.advanceTimersByTime(250);
  head.mockRejectedValueOnce(new TypeError());
  media.fail(2);
  await vi.advanceTimersByTimeAsync(1250);
  media.emit('playing');
  media.at(4.25);
  vi.advanceTimersByTime(250);
  head.mockResolvedValueOnce(Response.json({ error: { code: 'not_found' } }, { status: 404 }));
  media.fail(2);
  await vi.advanceTimersByTimeAsync(0);
  expect(meter.media.audiobook).toMatchObject({
    start_attempts: 1,
    recovery_attempts: 2,
    recovery_result: { success: 1, failed: 1 },
    fatal_errors: 1
  });
  expect(meter.audiobook.source_opens).toBe(2);
});

it.each(['failure', 'pause', 'success'])(
  'expires a pending lookup only once before a late %s',
  async (outcome) => {
    const { player, media, detail } = setup();
    const response = Promise.withResolvers<Response>();
    vi.stubGlobal('fetch', () => response.promise);
    const loaded = player.load(detail.book.id, 0);
    await vi.advanceTimersByTimeAsync(31_000);
    expect(meter.media.audiobook.start_result.timeout).toBe(1);
    if (outcome === 'pause') player.pause();
    if (outcome === 'failure') response.reject(new Error('offline'));
    else response.resolve(Response.json(detail));
    await loaded;
    if (outcome === 'success') {
      media.emit('playing');
      media.at(1);
      vi.advanceTimersByTime(250);
    }
    expect(meter.media.audiobook.start_attempts).toBe(1);
    expect(meter.media.audiobook.start_result).toEqual({
      timeout: 1,
      success: 0,
      cancelled: 0,
      failed: 0,
      interrupted: 0
    });
  }
);

it.each([false, true])(
  'attaches to a lookup started before this session (previous session %s)',
  async (previous) => {
    const { player, media, detail } = setup();
    const response = Promise.withResolvers<Response>();
    vi.stubGlobal('fetch', () => response.promise);
    if (!previous) connectMeter();
    const loaded = player.load(detail.book.id, 0);
    meter.finish();
    expect(meter.media.audiobook.start_result.cancelled).toBe(previous ? 1 : 0);
    meter = new PlaybackMeter(() => Date.now() / 1000);
    connectMeter(() => meter);
    response.resolve(Response.json(detail));
    await loaded;
    media.emit('playing');
    media.at(0.25);
    vi.advanceTimersByTime(250);
    media.at(0.5);
    vi.advanceTimersByTime(250);
    expect(meter.media.audiobook).toMatchObject({
      start_attempts: 0,
      start_seconds: { count: 0 },
      playing_seconds: 0.25
    });
  }
);

it('counts an unavailable bookmark without ending the active measurement', () => {
  const { player, media, detail } = setup();
  player.play(detail, 0);
  media.emit('playing');
  media.at(1);
  vi.advanceTimersByTime(250);
  player.play(detail, detail.book.duration_ms);
  media.at(1.25);
  vi.advanceTimersByTime(250);
  expect(player.playing).toBe(true);
  expect(meter.media.audiobook).toMatchObject({
    start_attempts: 2,
    start_result: { success: 1, failed: 1 },
    fatal_errors: 1,
    playing_seconds: 0.25
  });
  expect(meter.audiobook.source_opens).toBe(1);
});
