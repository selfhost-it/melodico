import { afterEach, expect, it, vi } from 'vitest';
import { FakeAudio } from '../player/fake-audio';
import { fakeBook } from './fake-book';
import { appBook, connectBook } from './player.svelte';
import { queryClient } from '../api/queries';
import { appPlayer, stopPlayer } from '../player/app';
import { booksKey } from './api';
import { listen } from './listen.svelte';

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
  appBook().setAllowed(false);
  appBook().setAllowed(true);
  queryClient.clear();
});

it.each(['card', 'island'])(
  'waits for the pause PUT then resumes the newer device position from the %s',
  async (entry) => {
    const detail = fakeBook();
    const player = appBook();
    vi.stubGlobal('Audio', FakeAudio);
    const put = Promise.withResolvers<Response>();
    const fetch = vi
      .fn()
      .mockReturnValueOnce(put.promise)
      .mockResolvedValueOnce(Response.json(detail))
      .mockResolvedValueOnce(new Response(null, { headers: { 'X-Melodico-Stream': 'original' } }));
    vi.stubGlobal('fetch', fetch);
    player.play(detail, 0);
    const media = player.audio as unknown as FakeAudio;
    media.emit('playing');
    media.at(2);
    listen(3);
    const resume = entry === 'card' ? listen(3) : player.toggle();
    await Promise.resolve();
    expect(fetch).toHaveBeenCalledTimes(1);
    expect(JSON.parse(fetch.mock.calls[0][1].body)).toEqual({
      position_ms: 2000,
      file: { id: 4, position_ms: 2000 },
      order: { client_id: expect.any(Number), sequence: expect.any(Number), automatic: false }
    });
    put.resolve(Response.json({ ...detail.book.progress, position_ms: 2000 }));
    await resume;
    expect(fetch.mock.calls[1][0]).toBe('/api/audiobooks/3');
    expect(player.position).toBe(12345);
    expect(player.audio?.currentTime).toBe(12.345);
  }
);

it('keeps the paused position and the next save after automatic completion', async () => {
  vi.useFakeTimers();
  vi.stubGlobal('Audio', FakeAudio);
  const detail = fakeBook();
  detail.book.duration_ms = 600_000;
  detail.chapters[1].end_ms = detail.book.duration_ms;
  const saves: number[] = [];
  vi.stubGlobal('fetch', async (_url: string, init: RequestInit) => {
    if (init.method === 'HEAD')
      return new Response(null, { headers: { 'X-Melodico-Stream': 'original' } });
    if (init.method === 'GET') return Response.json(detail);
    const { position_ms } = JSON.parse(String(init.body));
    saves.push(position_ms);
    const finished = detail.book.duration_ms - position_ms < 120_000;
    detail.book.progress = { ...detail.book.progress!, position_ms, finished };
    detail.book.status = finished ? 'finished' : 'in_progress';
    return Response.json(detail.book.progress);
  });
  const player = appBook();
  player.play(detail, 0);
  const media = player.audio as unknown as FakeAudio;
  media.emit('playing');
  media.at(510);
  player.pause();
  await player.settled();
  expect(detail.book.progress).toMatchObject({ position_ms: 510_000, finished: true });

  await player.resume();
  expect(player.position).toBe(510_000);
  const resumed = player.audio as unknown as FakeAudio;
  expect(resumed.currentTime).toBe(510);
  resumed.emit('playing');
  for (let i = 0; i < 3; i++) {
    resumed.at(resumed.currentTime + 5);
    await vi.advanceTimersByTimeAsync(5000);
  }
  expect(saves).toEqual([510_000, 510_000, 525_000]);
  expect(detail.book.progress?.finished).toBe(true);
});

it('isolates a timed-out PUT and the queued pause from the next login', async () => {
  vi.useFakeTimers();
  const detail = fakeBook();
  vi.stubGlobal('Audio', FakeAudio);
  const slow = Promise.withResolvers<Response>();
  const fetch = vi.fn().mockReturnValueOnce(slow.promise);
  vi.stubGlobal('fetch', fetch);
  const player = appBook();
  player.play(detail, 0);
  const media = player.audio as unknown as FakeAudio;
  media.emit('playing');
  media.at(2);
  player.flush();
  await Promise.resolve();
  media.at(3);
  const signingOut = stopPlayer();
  const oldQueue = player.settled();
  await vi.advanceTimersByTimeAsync(10000);
  await signingOut;
  expect(fetch.mock.calls[0][1].signal.aborted).toBe(true);
  player.setAllowed(true);
  queryClient.setQueryData([...booksKey, 3], detail);
  queryClient.setQueryData([...booksKey, 'catalogue'], [detail.book]);
  slow.resolve(Response.json({ ...detail.book.progress, position_ms: 2000 }));
  await oldQueue;
  expect(fetch).toHaveBeenCalledTimes(1);
  expect(queryClient.getQueryData([...booksKey, 3])).toEqual(detail);
  expect(queryClient.getQueryData([...booksKey, 'catalogue'])).toEqual([detail.book]);
});

it.each(['music', 'radio'])('ignores a late Home resume after selecting %s', async (source) => {
  vi.stubGlobal('document', new EventTarget());
  vi.stubGlobal('addEventListener', vi.fn());
  vi.stubGlobal('removeEventListener', vi.fn());
  vi.stubGlobal('Audio', FakeAudio);
  const late = Promise.withResolvers<Response>();
  const fetch = vi.fn().mockReturnValueOnce(late.promise).mockResolvedValue(new Response());
  vi.stubGlobal('fetch', fetch);
  const music = appPlayer();
  const radio = { stop: vi.fn(), expanded: false, onstart: vi.fn() as () => void };
  const disconnect = connectBook(music, radio);
  try {
    const accept = vi.fn(() => true);
    const loading = appBook().load(3, undefined, accept);
    await Promise.resolve();
    expect(fetch).toHaveBeenCalledOnce();
    if (source === 'music') music.play([{ id: 2, title: 'Track', duration_ms: 30000 }]);
    else radio.onstart();
    late.resolve(Response.json(fakeBook()));
    await loading;
    expect(accept).not.toHaveBeenCalled();
    expect(appBook().detail).toBeNull();
    expect(radio.stop).not.toHaveBeenCalled();
    if (source === 'music') expect(music.playing).toBe(true);
  } finally {
    disconnect();
    await stopPlayer();
  }
});

it('settles the progress write while the menu still waits for the catalogue', async () => {
  const refresh = Promise.withResolvers<void>();
  const invalidate = vi
    .spyOn(queryClient, 'invalidateQueries')
    .mockReturnValueOnce(refresh.promise);
  vi.stubGlobal('fetch', vi.fn().mockResolvedValue(new Response(null, { status: 204 })));
  const player = appBook();
  const restored = vi.fn();
  const settled = vi.fn();
  try {
    const action = player.mark(3, null)?.then(restored);
    void player.settled().then(settled);
    await vi.waitFor(() => expect(settled).toHaveBeenCalledOnce());
    expect(invalidate).toHaveBeenCalledWith({ queryKey: booksKey });
    expect(restored).not.toHaveBeenCalled();
    refresh.resolve();
    await action;
    expect(restored).toHaveBeenCalledOnce();
  } finally {
    refresh.resolve();
    invalidate.mockRestore();
  }
});

it('queues marking the book finished after its previous save', async () => {
  vi.stubGlobal('Audio', FakeAudio);
  const slow = Promise.withResolvers<Response>();
  const fetch = vi
    .fn()
    .mockReturnValueOnce(slow.promise)
    .mockResolvedValue(Response.json({ finished: true }));
  vi.stubGlobal('fetch', fetch);
  const player = appBook();
  player.play(fakeBook(), 0);
  const media = player.audio as unknown as FakeAudio;
  media.emit('playing');
  media.at(1);
  player.flush();
  await Promise.resolve();
  media.at(2);
  player.mark(3, 20000);
  expect(player.detail).toBeNull();
  expect(fetch).toHaveBeenCalledOnce();
  slow.resolve(Response.json({ position_ms: 1000 }));
  await player.settled();
  expect(fetch).toHaveBeenCalledTimes(2);
  const first = JSON.parse(fetch.mock.calls[0][1].body);
  const last = JSON.parse(fetch.mock.calls[1][1].body);
  expect(last.position_ms).toBe(20000);
  expect(last.order.client_id).toBe(first.order.client_id);
  expect(last.order.sequence).toBeGreaterThan(first.order.sequence);
  expect(last.order.automatic).toBe(false);
});

it.each([3, 4])('finishing book %i cancels only a pending resume of the same book', async (id) => {
  vi.stubGlobal('Audio', FakeAudio);
  const player = appBook();
  const late = Promise.withResolvers<Response>();
  const fetch = vi
    .fn()
    .mockReturnValueOnce(late.promise)
    .mockResolvedValueOnce(Response.json({ finished: true, position_ms: 20000 }))
    .mockResolvedValueOnce(new Response(null, { headers: { 'X-Melodico-Stream': 'original' } }));
  vi.stubGlobal('fetch', fetch);
  if (id !== 3) {
    const other = fakeBook();
    other.book.id = id;
    player.play(other, 0);
  }
  const loading = listen(3);
  await Promise.resolve();
  expect(fetch.mock.calls[0][0]).toBe('/api/audiobooks/3');
  player.mark(id, 20000);
  await player.settled();
  expect(fetch.mock.calls[0][1].signal.aborted).toBe(id === 3);
  late.resolve(Response.json(fakeBook()));
  await loading;
  expect(player.playing).toBe(id !== 3);
  expect(player.detail?.book.id).toBe(id === 3 ? undefined : 3);
  expect(fetch.mock.calls[1][0]).toBe('/api/audiobooks/' + id + '/progress');
});

it('uses HTTP keepalive for both normal and immediate saves but updates the cache only normally', async () => {
  vi.stubGlobal('Audio', FakeAudio);
  const detail = fakeBook();
  const fetch = vi
    .fn()
    .mockResolvedValueOnce(Response.json({ ...detail.book.progress, position_ms: 1000 }))
    .mockResolvedValueOnce(Response.json({ ...detail.book.progress, position_ms: 2000 }));
  vi.stubGlobal('fetch', fetch);
  queryClient.setQueryData([...booksKey, 3], detail);
  const player = appBook();
  player.play(detail, 0);
  const media = player.audio as unknown as FakeAudio;
  media.emit('playing');
  for (const immediate of [false, true]) {
    media.at(immediate ? 2 : 1);
    player.flush(immediate);
    await player.settled();
    expect(fetch.mock.lastCall?.[1]).toMatchObject({ method: 'PUT', keepalive: true });
    expect(queryClient.getQueryData([...booksKey, 3])).toMatchObject({
      book: { progress: { position_ms: 1000 } }
    });
  }
  expect(fetch).toHaveBeenCalledTimes(2);
});

it('keeps a late PUT and queued seeks attached to their book across a switch', async () => {
  vi.stubGlobal('Audio', FakeAudio);
  const late = Promise.withResolvers<Response>();
  const fetch = vi
    .fn()
    .mockReturnValueOnce(late.promise)
    .mockImplementation(() => Promise.resolve(Response.json({ position_ms: 0 })));
  vi.stubGlobal('fetch', fetch);
  const player = appBook();
  player.play(fakeBook(), 0);
  const first = player.audio as unknown as FakeAudio;
  first.emit('playing');
  first.at(1);
  player.flush();
  await Promise.resolve();
  player.pause();
  player.seek(5000);
  const other = fakeBook();
  other.book.id = 4;
  player.play(other, 0);
  const second = player.audio as unknown as FakeAudio;
  second.emit('playing');
  second.at(2);
  first.at(12);
  player.pause();
  expect(fetch).toHaveBeenCalledOnce();
  late.resolve(Response.json({ position_ms: 1000 }));
  await player.settled();
  expect(fetch.mock.calls.map(([url, init]) => [url, JSON.parse(init.body).position_ms])).toEqual([
    ['/api/audiobooks/3/progress', 1000],
    ['/api/audiobooks/3/progress', 5000],
    ['/api/audiobooks/4/progress', 2000]
  ]);
  expect(player.position).toBe(2000);
});

it('disconnects page, audio and timer callbacks even during a deferred seek', async () => {
  vi.useFakeTimers();
  const page = new EventTarget();
  const doc = Object.assign(new EventTarget(), { visibilityState: 'hidden' });
  vi.stubGlobal('document', doc);
  vi.stubGlobal('addEventListener', page.addEventListener.bind(page));
  vi.stubGlobal('removeEventListener', page.removeEventListener.bind(page));
  vi.stubGlobal('Audio', FakeAudio);
  vi.stubGlobal(
    'fetch',
    vi
      .fn()
      .mockResolvedValueOnce(new Response(null, { headers: { 'X-Melodico-Stream': 'original' } }))
      .mockImplementation(async () => Response.json({ position_ms: 1000 }))
  );
  const music = { playing: false, turns: 0, pause: vi.fn(), engine: { volume: 1, muted: false } };
  const start = vi.fn();
  const radio = { stop: vi.fn(), expanded: false, onstart: start };
  const player = appBook();
  const disconnect = connectBook(music, radio);
  player.play(fakeBook(), 0);
  const media = player.audio as unknown as FakeAudio;
  media.emit('playing');
  expect(vi.getTimerCount()).toBe(2); // Progress saves and stall detection.
  media.readyState = 0;
  player.seek(1000);
  await Promise.resolve();
  const previous = media.src;
  disconnect();
  await player.settled();
  const flush = vi.spyOn(player, 'flush');
  try {
    page.dispatchEvent(new Event('pagehide'));
    doc.dispatchEvent(new Event('visibilitychange'));
    media.src = previous;
    media.emit('loadedmetadata');
    expect(media.currentTime).toBe(0);
    media.emit('playing');
    media.at(4);
    media.emit('ended');
    expect(flush).not.toHaveBeenCalled();
    expect(vi.getTimerCount()).toBe(0);
    expect(player.position).toBe(0);
    expect(radio.onstart).toBe(start);
    expect(player.onstart).toBeUndefined();
  } finally {
    flush.mockRestore();
  }
});
