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
      order: { client_id: expect.any(Number), sequence: expect.any(Number) }
    });
    put.resolve(Response.json({ ...detail.book.progress, position_ms: 2000 }));
    await resume;
    expect(fetch.mock.calls[1][0]).toBe('/api/audiobooks/3');
    expect(player.position).toBe(12345);
    expect(player.audio?.currentTime).toBe(12.345);
  }
);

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
  player.finish(3, 20000);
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
  player.finish(id, 20000);
  await player.settled();
  expect(fetch.mock.calls[0][1].signal.aborted).toBe(id === 3);
  late.resolve(Response.json(fakeBook()));
  await loading;
  expect(player.playing).toBe(id !== 3);
  expect(player.detail?.book.id).toBe(id === 3 ? undefined : 3);
  expect(fetch.mock.calls[1][0]).toBe('/api/audiobooks/' + id + '/progress');
});
