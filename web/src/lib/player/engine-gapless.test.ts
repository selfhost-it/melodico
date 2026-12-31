import { afterEach, it, expect, vi } from 'vitest';
import { fixture, first, second } from './engine-fixture';
import { FakeAudioContext, fakeBuffer } from './fake-context';
import { OFF } from './playback';

afterEach(() => {
  vi.useRealTimers();
});

async function pair(repeat = false, fail = false, pending?: Promise<Response>) {
  vi.useFakeTimers();
  const ctx = new FakeAudioContext();
  const { engine, audios, advanced } = fixture();
  const a = { ...first, duration_ms: 8000 },
    b = repeat ? a : { ...second, duration_ms: 8000 };
  const fetch = vi.fn(async (input: RequestInfo | URL) =>
    pending && String(input).includes('/8/')
      ? pending
      : new Response('audio', { status: fail && String(input).includes('/8/') ? 503 : 200 })
  );
  ctx.decodeAudioData = async () => fakeBuffer(8);
  const player = engine({
    context: ctx.create,
    fetch,
    playback: () => ({ ...OFF, gapless: true })
  });
  player.play(a);
  player.next = b;
  audios[0].emit('playing');
  audios[0].at(0.25);
  await vi.advanceTimersByTimeAsync(10);
  audios[0].at(0.5);
  ctx.currentTime = 0.4;
  await vi.advanceTimersByTimeAsync(410);
  expect(player.mode).toBe('buffer');
  return { ctx, player, fetch, advanced, audios, b };
}

it('starts exactly at the end and promotes without a restart', async () => {
  const { ctx, player, advanced, audios, b } = await pair();
  const [a, next] = ctx.buffers;
  expect(next.args[0]).toBe(a.args[0] + a.args[2]);
  expect(audios[1].src).toBe('');
  ctx.currentTime = next.args[0];
  a.onended!();
  expect(advanced).toEqual([b]);
  expect(player.state).toBe('playing');
  expect(player.seam).toBe(0);
  expect(ctx.buffers).toHaveLength(2);
  expect(next.stopped).toBe(false);
});
it('cancels the queued source on a new next track', async () => {
  const { ctx, player } = await pair();
  player.next = first;
  expect(ctx.buffers[1].stopped).toBe(true);
});
it('cancels for pause and seek and schedules again from the new end', async () => {
  const { ctx, player } = await pair();
  player.pause();
  expect(ctx.buffers[1].stopped).toBe(true);
  player.resume();
  vi.advanceTimersByTime(250);
  expect(ctx.buffers).toHaveLength(4);
  player.seek(3);
  expect(ctx.buffers[3].stopped).toBe(true);
  await vi.advanceTimersByTimeAsync(260);
  expect(ctx.buffers.at(-1)?.args[0]).toBeCloseTo(5.4);
});
it('reuses the decoded data on repeat and on manual play', async () => {
  const { ctx, player, fetch, b } = await pair(true);
  expect(ctx.buffers[0].buffer).toBe(ctx.buffers[1].buffer);
  player.play(b);
  expect(player.mode).toBe('buffer');
  expect(ctx.buffers[1].stopped).toBe(true);
  expect(ctx.buffers[2].buffer).toBe(ctx.buffers[0].buffer);
  expect(fetch).toHaveBeenCalledTimes(1);
});
it('uses the spare element if decoding fails', async () => {
  const { ctx, player, audios } = await pair(false, true);
  expect(audios[1].src).toContain('/8/');
  ctx.buffers[0].onended!();
  expect(player.mode).toBe('element');
  expect(audios[1].paused).toBe(false);
  expect(player.seam).toBeNull();
});

it('preloads after a twelve-minute track even when the next buffer is ready', async () => {
  vi.useFakeTimers();
  const ctx = new FakeAudioContext();
  const { engine, audios } = fixture();
  const fetch = vi.fn(async () => new Response('audio'));
  const player = engine({
    context: ctx.create,
    fetch,
    playback: () => ({ ...OFF, gapless: true })
  });
  player.play({ ...first, duration_ms: 720000 });
  player.next = second;
  audios[0].emit('playing');
  audios[0].at(660);
  await vi.advanceTimersByTimeAsync(10);
  expect(fetch).toHaveBeenCalledOnce();
  expect(audios[1].src).toBe('');
  audios[0].at(705);
  expect(audios[1].src).toContain('/8/');
  audios[0].emit('ended');
  expect(player.mode).toBe('element');
  expect(audios[1].paused).toBe(false);
  expect(ctx.buffers).toHaveLength(0);
});

it('promotes the preloaded element if the next download is still pending at ended', async () => {
  const { ctx, player, audios } = await pair(false, false, new Promise(() => {}));
  expect(audios[1].src).toContain('/8/');
  ctx.buffers[0].onended!();
  expect(player.mode).toBe('element');
  expect(audios[1].paused).toBe(false);
  expect(player.track?.id).toBe(second.id);
});

it('releases the fallback when the buffer arrives before ended', async () => {
  let finish!: (response: Response) => void;
  const pending = new Promise<Response>((resolve) => (finish = resolve));
  const { ctx, audios } = await pair(false, false, pending);
  expect(audios[1].src).toContain('/8/');
  finish(new Response('audio'));
  await vi.advanceTimersByTimeAsync(10);
  expect(audios[1].src).toBe('');
  const [a, next] = ctx.buffers;
  expect(next.args[0]).toBe(a.args[0] + a.args[2]);
});

it('reserves the second stream for preload when the current download stalls', async () => {
  vi.useFakeTimers();
  const { engine, audios } = fixture();
  const ctx = new FakeAudioContext();
  const fetch = vi.fn(
    (_url: RequestInfo | URL, init?: RequestInit) =>
      new Promise<Response>((_, reject) => init?.signal?.addEventListener('abort', () => reject()))
  );
  const player = engine({
    context: ctx.create,
    fetch,
    playback: () => ({ ...OFF, gapless: true })
  });
  player.play(first);
  player.next = second;
  audios[0].emit('playing');
  audios[0].at(140);
  await vi.advanceTimersByTimeAsync(10);
  audios[0].at(185);
  await vi.advanceTimersByTimeAsync(10);
  expect(fetch.mock.calls[0][1]?.signal?.aborted).toBe(true);
  expect(fetch).toHaveBeenCalledOnce();
  expect(audios[1].src).toContain('/8/');
});

it.each([10, 15])('preloads immediately while a %i s intro is still decoding', async (seconds) => {
  vi.useFakeTimers();
  const { engine, audios } = fixture();
  const ctx = new FakeAudioContext();
  const fetch = vi.fn(() => new Promise<Response>(() => {}));
  const player = engine({
    context: ctx.create,
    fetch,
    playback: () => ({ ...OFF, gapless: true })
  });
  player.play({ ...first, duration_ms: seconds * 1000 });
  player.next = second;
  const [intro, spare] = audios;
  intro.emit('playing');
  intro.at(0.25);
  await vi.advanceTimersByTimeAsync(10);
  expect(fetch).toHaveBeenCalledOnce();
  expect(spare.preload).toBe('auto');
  expect(spare.src).toContain('/8/');
  intro.at(seconds - 3);
  intro.emit('ended');
  expect(spare.paused).toBe(false);
  expect(player.track?.id).toBe(second.id);
  player.stop();
});

it('gives both downloading elements priority over decoding a short track', async () => {
  vi.useFakeTimers();
  const { engine, audios } = fixture();
  const ctx = new FakeAudioContext();
  const fetch = vi.fn(async () => new Response('audio'));
  const player = engine({
    context: ctx.create,
    fetch,
    playback: () => ({ ...OFF, gapless: true })
  });
  player.play({ ...first, duration_ms: 10000 });
  player.next = second;
  const [intro, spare] = audios;
  intro.networkState = 2;
  intro.emit('playing');
  intro.at(0.25);
  await vi.advanceTimersByTimeAsync(10);
  expect(spare.src).toContain('/8/');
  expect(fetch).not.toHaveBeenCalled();
  intro.networkState = 1;
  intro.at(0.5);
  await vi.advanceTimersByTimeAsync(10);
  expect(fetch).toHaveBeenCalled();
  player.stop();
});

it('keeps the same short-track decode across renewed element downloads', async () => {
  vi.useFakeTimers();
  const { engine, audios } = fixture();
  const ctx = new FakeAudioContext();
  ctx.decodeAudioData = async () => fakeBuffer(15);
  let finish!: (response: Response) => void;
  const pending = new Promise<Response>((resolve) => (finish = resolve));
  const fetch = vi.fn<typeof globalThis.fetch>(() => pending);
  const player = engine({
    context: ctx.create,
    fetch,
    playback: () => ({ ...OFF, gapless: true })
  });
  const track = { ...first, duration_ms: 15000 };
  player.play(track);
  player.next = track;
  const [intro] = audios;
  intro.emit('playing');
  intro.at(0.25);
  await vi.advanceTimersByTimeAsync(10);
  expect(fetch).toHaveBeenCalledOnce();
  intro.networkState = 2;
  intro.at(0.5);
  expect(fetch.mock.calls[0][1]?.signal?.aborted).toBe(false);
  finish(new Response('audio'));
  await vi.advanceTimersByTimeAsync(10);
  intro.at(0.75);
  ctx.currentTime = 0.4;
  await vi.advanceTimersByTimeAsync(410);
  expect(player.mode).toBe('buffer');
  expect(fetch).toHaveBeenCalledOnce();
  player.stop();
});

it('streams into a long track and can prepare a shorter replacement after seeking back', async () => {
  vi.useFakeTimers();
  const { engine, audios } = fixture();
  const ctx = new FakeAudioContext();
  const fetch = vi.fn(async () => new Response('audio'));
  const player = engine({
    context: ctx.create,
    fetch,
    playback: () => ({ ...OFF, gapless: true })
  });
  player.play(first);
  player.next = { ...second, duration_ms: 600_001 };
  audios[0].emit('playing');
  audios[0].at(1);
  audios[0].at(145);
  await vi.advanceTimersByTimeAsync(10);
  expect(fetch).not.toHaveBeenCalled();
  expect(audios[1].src).toBe('');
  audios[0].at(185);
  expect(audios[1].src).toContain('/8/');
  player.next = { ...second, id: 9, duration_ms: 600_000 };
  expect(audios[1].src).toBe('');
  audios[0].at(140);
  await vi.advanceTimersByTimeAsync(10);
  expect(fetch).toHaveBeenCalledTimes(2);
  player.stop();
});

it('cancels the extra read when a queue edit rules out a buffered transition', async () => {
  vi.useFakeTimers();
  const { engine, audios } = fixture();
  const ctx = new FakeAudioContext();
  const fetch = vi.fn(
    (_url: RequestInfo | URL, init?: RequestInit) =>
      new Promise<Response>((_, reject) => init?.signal?.addEventListener('abort', () => reject()))
  );
  const player = engine({
    context: ctx.create,
    fetch,
    playback: () => ({ ...OFF, gapless: true })
  });
  player.play(first);
  player.next = second;
  audios[0].emit('playing');
  audios[0].at(1);
  await vi.advanceTimersByTimeAsync(10);
  player.next = { ...second, id: 9, duration_ms: 720_000 };
  expect(fetch.mock.calls[0][1]?.signal?.aborted).toBe(true);
  expect(audios[0].paused).toBe(false);
  audios[0].at(185);
  expect(audios[1].src).toContain('/9/');
  player.stop();
});

it('uses a cached short successor for the following seam while its element still loads', async () => {
  vi.useFakeTimers();
  const { engine, audios } = fixture();
  const ctx = new FakeAudioContext();
  ctx.decodeAudioData = async () => fakeBuffer(8);
  const player = engine({
    context: ctx.create,
    fetch: async () => new Response('audio'),
    playback: () => ({ ...OFF, gapless: true })
  });
  const short = { ...second, duration_ms: 8000 };
  player.play({ ...first, duration_ms: 720_000 });
  player.next = short;
  const [long, incoming] = audios;
  long.emit('playing');
  long.at(660);
  await vi.advanceTimersByTimeAsync(10);
  long.at(705);
  incoming.networkState = 2;
  long.emit('ended');
  player.next = { ...short, id: 9 };
  incoming.emit('playing');
  incoming.at(0.25);
  await vi.advanceTimersByTimeAsync(10);
  ctx.currentTime = 0.4;
  await vi.advanceTimersByTimeAsync(410);
  expect(player.mode).toBe('buffer');
  const [current, next] = ctx.buffers;
  expect(next.args[0]).toBe(current.args[0] + current.args[2]);
  player.stop();
});
