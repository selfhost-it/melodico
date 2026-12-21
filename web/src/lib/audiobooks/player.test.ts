import { connectMediaSession } from '../player/media-session.svelte';
import { run } from '../player/shortcuts';
import { afterEach, expect, it, vi } from 'vitest';
import { FakeAudio } from '../player/fake-audio';
import { Player } from '../player/player.svelte';
import { BookPreferences } from './book-prefs';
import { fakeBook } from './fake-book';
import { BookPlayer, connectBook } from './player.svelte';
import { destination } from './navigation';

function setup(single = true, kind = 'original') {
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
  return { media, save, player, detail, remote };
}
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

it.each([
  [true, 12.345, 4],
  [false, 2.345, 5]
] as const)('resumes with file-relative time (single file %s)', async (single, time, id) => {
  const { player, detail, media } = setup(single);
  player.play(detail);
  await Promise.resolve();
  expect(media.src).toContain('/api/audiobooks/3/files/' + id + '/stream?quality=auto');
  expect(media.currentTime).toBeCloseTo(time);
  expect(player.chapter?.idx).toBe(1);
  await player.stop();
});

it('resumes progress from another device at the account speed without a local choice', async () => {
  const { player, detail, media } = setup();
  vi.stubGlobal('localStorage', { getItem: () => null, setItem: vi.fn() });
  player.preferences = new BookPreferences(1, () => ({
    book_speed: 1.5,
    book_skip_back: 15,
    book_skip_forward: 30
  }));
  player.play(detail);
  await Promise.resolve();
  expect(player.position).toBe(detail.book.progress!.position_ms);
  expect(media).toMatchObject({ playbackRate: 1.5 });
  await player.stop();
});

it('replays an automatically finished book from zero but honors an explicit position', async () => {
  const { player, detail, media } = setup();
  detail.book.status = 'finished';
  detail.book.progress!.finished = true;
  player.play(detail);
  expect(player.position).toBe(0);
  expect(player.chapter?.idx).toBe(0);
  expect(media.currentTime).toBe(0);
  player.play(detail, 11_000);
  expect(player.position).toBe(11_000);
  await player.stop();
});

it('changes file at the boundary, uses offset on transcodes and finishes', async () => {
  const { player, detail, media, save } = setup(false, 'mp3');
  player.play(detail, 0);
  media.emit('playing');
  media.emit('ended');
  expect(media.src).toContain('/files/5/');
  expect(player.position).toBe(10000);
  player.seek(12000);
  await Promise.resolve();
  expect(media.src).toContain('offset=2.000');
  media.emit('playing');
  media.at(1);
  expect(player.position).toBe(13000);
  media.emit('ended');
  expect(player.playing).toBe(false);
  await player.stop();
  expect(save).toHaveBeenLastCalledWith(3, 20000, false, expect.any(AbortSignal));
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

it('pauses music without moving its queue, index or playback position', async () => {
  vi.stubGlobal('document', new EventTarget());
  vi.stubGlobal('addEventListener', vi.fn());
  vi.stubGlobal('removeEventListener', vi.fn());
  const audios: FakeAudio[] = [];
  const music = new Player({
    create: () => {
      const audio = new FakeAudio();
      audios.push(audio);
      return audio as unknown as HTMLAudioElement;
    }
  });
  music.play(
    [1, 2].map((id) => ({ id, title: String(id), duration_ms: 60000 })),
    1
  );
  audios[0].emit('playing');
  audios[0].at(16);
  const { player, detail } = setup();
  const disconnect = connectBook(music, { stop: vi.fn(), expanded: false }, player);
  try {
    player.play(detail, 0);
    expect(music.engine.state).toBe('paused');
    await player.stop();
    expect(music.queue.tracks.map((t) => t.id)).toEqual([1, 2]);
    expect(music.queue.index).toBe(1);
    expect(music.engine.position).toBe(16);
  } finally {
    disconnect();
    vi.unstubAllGlobals();
  }
});

it('preserves pitch and speed on a seek, new file and resume, resetting on revocation', async () => {
  const { player, detail, media, save } = setup(false);
  player.play(detail, 0);
  player.setSpeed(2);
  player.setSpeed(2.5);
  player.seek(5000);
  await Promise.resolve();
  expect(media).toMatchObject({
    playbackRate: 2,
    defaultPlaybackRate: 2,
    preservesPitch: true
  });
  media.emit('ended');
  expect(media.src).toContain('/files/5/');
  expect(media).toMatchObject({ playbackRate: 2 });
  player.pause();
  await Promise.resolve();
  player.setSpeed(0.8);
  player.setSpeed(0.75);
  await player.resume();
  await Promise.resolve();
  expect(media).toMatchObject({ playbackRate: 0.8, preservesPitch: true });
  media.emit('playing');
  media.at(4);
  player.setAllowed(false);
  player.play(detail);
  expect(player.detail).toBeNull();
  expect(player.speed).toBe(1);
  expect(media.paused).toBe(true);
  await player.stop();
  expect(save).toHaveBeenCalledTimes(1);
});

it.each([true, false])(
  'moves by book time across chapters and clamps skips (single %s)',
  async (single) => {
    const { player, detail, media, save } = setup(single);
    detail.book.duration_ms = 70000;
    detail.chapters[1].end_ms = 70000;
    player.play(detail, 0);
    player.move('forward');
    await Promise.resolve();
    expect(media.currentTime).toBe(single ? 30 : 20);
    player.pause();
    player.move('back');
    expect(player.position).toBe(15000);
    player.move('previous');
    expect(player.position).toBe(0);
    player.move('next');
    player.move('next');
    expect(player.position).toBe(10000);
    player.move('back');
    expect(player.position).toBe(0);
    expect(player.playing).toBe(false);
    await player.resume();
    player.seek(60000);
    player.move('forward');
    expect(player.playing).toBe(false);
    await player.stop();
    expect(save).toHaveBeenLastCalledWith(3, 70000, false, expect.any(AbortSignal));
  }
);

it('hands the media keys and keyboard back to the same queue after the book closes', async () => {
  const { player, detail, remote } = setup();
  const music = new Player({ create: () => new FakeAudio() as unknown as HTMLAudioElement });
  music.restore([{ id: 7, title: 'Track', duration_ms: 60000 }], 0, 17);
  const handlers = new Map<string, MediaSessionActionHandler>();
  const session = {
    setActionHandler(action: string, handler: MediaSessionActionHandler) {
      handlers.set(action, handler);
    }
  };
  const disconnect = connectMediaSession(
    music,
    session as unknown as MediaSession,
    class {} as unknown as typeof MediaMetadata,
    undefined,
    player
  );
  const action = (action: MediaSessionAction, seekTime?: number) =>
    handlers.get(action)!({ action, seekTime });
  player.play(detail, 0);
  action('pause');
  run('next', music, undefined, player);
  action('seekto', 2);
  expect(player.position).toBe(12000);
  action('previoustrack');
  expect(player.position).toBe(0);
  action('nexttrack');
  action('seekforward');
  expect(player.position).toBe(20000);
  action('seekbackward');
  expect(player.position).toBe(5000);
  await action('play');
  expect(player.playing).toBe(true);
  expect(player.position).toBe(5000);
  action('pause');
  await player.settled();
  remote.position_ms = 14000;
  await action('play');
  expect(player.position).toBe(14000);
  action('pause');
  await player.settled();
  remote.position_ms = 17000;
  run('toggle', music, undefined, player);
  await vi.waitFor(() => expect(player.position).toBe(17000));
  await player.stop();
  expect(music.engine.position).toBe(17);
  action('seekforward');
  expect(music.engine.position).toBe(27);
  disconnect();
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

it('keeps an explicit skip or bookmark at the end paused, but permits replay', async () => {
  const { player, media, detail, save } = setup();
  const end = destination(detail, detail.book.progress!.position_ms, 'forward');
  player.play(detail, end);
  await player.settled();
  expect(player.position).toBe(detail.book.duration_ms);
  expect(player.playing).toBe(false);
  expect(media.plays).toBe(0);
  expect(save).toHaveBeenCalledWith(3, 20000, false, expect.any(AbortSignal));
  await player.resume();
  expect(player.position).toBe(0);
  expect(media.plays).toBe(1);
  player.play(detail, detail.book.duration_ms);
  expect(player.position).toBe(20000);
  expect(player.playing).toBe(false);
  await player.stop();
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
