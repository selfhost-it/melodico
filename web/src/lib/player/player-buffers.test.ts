import { afterEach, expect, it, vi } from 'vitest';
import { toasts } from '../components/toast.svelte';
import { m } from '../paraglide/messages';
import type { FakeGain } from './fake-context';
import { decoding, first, pair, second } from './player-buffer-fixture';
import { QueueSync } from './sync';

afterEach(() => {
  toasts.splice(0);
  vi.restoreAllMocks();
  vi.useRealTimers();
});

it('releases the last PCM on natural end and preserves the saved selection', async () => {
  const { player, ctx, cached, end } = await pair();
  const decoded = player.engine['decoded'];
  expect(cached(first.id)).toBe(ctx.buffers[0].buffer);
  expect(cached(second.id)).toBe(ctx.buffers[1].buffer);
  expect(cached(first.id)).not.toBe(cached(second.id));
  end(0);
  expect(cached(first.id)).toBeUndefined();
  expect(player.engine.seam).toBe(0);
  expect(player.engine.track?.id).toBe(second.id);
  const voice = decoded.current!.audio;
  expect(voice['buffer']).toBe(ctx.buffers[1].buffer);
  expect(cached(second.id)).toBe(voice['buffer']);
  end(1);
  expect(player.engine.state).toBe('idle');
  expect(player.engine.track).toEqual(second);
  expect(player.engine.duration).toBe(8);
  expect(player.queue.current).toEqual(second);
  expect(new QueueSync(player).body()).toEqual({
    track_ids: [7, 8],
    current_index: 1,
    position_ms: 8000
  });
  expect(decoded.current).toBeUndefined();
  expect(voice['buffer']).toBeNull();
  expect((voice.gain as unknown as FakeGain).connections).toHaveLength(0);
  expect(cached(second.id)).toBeUndefined();
  expect(vi.getTimerCount()).toBe(0);
  player.clear();
  player.toggle();
  expect(player.engine.track).toBeNull();
  expect(player.engine.position).toBe(0);
  player.engine.dispose();
});

it('shares a single decode on repeat-one and drops it on manual next', async () => {
  const { player, ctx, fetch, cached, end } = await pair(true);
  expect(fetch).toHaveBeenCalledOnce();
  expect(ctx.buffers[1].buffer).toBe(ctx.buffers[0].buffer);
  end(0);
  expect(player.queue.current).toEqual(first);
  expect(player.engine.state).toBe('playing');
  expect(cached(first.id)).toBe(ctx.buffers[1].buffer);
  player.next();
  expect(player.queue.current).toEqual(second);
  expect(ctx.buffers[1].stopped).toBe(true);
  expect(cached(first.id)).toBeUndefined();
  expect(player.engine.mode).toBe('element');
  player.clear();
  player.engine.dispose();
});

it('promotes the scheduled track on manual next without another fetch', async () => {
  const { player, ctx, fetch, cached } = await pair();
  player.next();
  expect(ctx.buffers[0].stopped).toBe(true);
  expect(ctx.buffers[1].stopped).toBe(true);
  expect(ctx.buffers[2].buffer).toBe(ctx.buffers[1].buffer);
  expect(cached(first.id)).toBeUndefined();
  expect(cached(second.id)).toBe(ctx.buffers[2].buffer);
  expect(fetch).toHaveBeenCalledTimes(2);
  player.clear();
  player.engine.dispose();
});

it.each([0, 30_000])('replays the final track only once after %i ms', async (delay) => {
  const { player, ctx, elements, fetch, end } = await pair();
  const [current, spare, focus] = elements;
  end(0);
  const stale = ctx.buffers[1].onended!;
  const plays = current.plays;
  if (!delay)
    player.onchange = () => {
      player.onchange = undefined;
      player.toggle();
    };
  end(1);
  player.onchange = undefined;
  if (delay) {
    await vi.advanceTimersByTimeAsync(delay);
    current.at(0);
    expect(player.engine.position).toBe(8);
    expect(focus.paused).toBe(true);
    player.resume();
  }
  expect(current.src).toContain('/8/stream?');
  expect(current.plays).toBe(plays + 1);
  expect(player.engine.position).toBe(0);
  expect(player.engine.state).toBe('loading');
  current.emit('playing');
  stale();
  // Longer than the track, shorter than the silence of a stream that broke.
  await vi.advanceTimersByTimeAsync(9000);
  current.at(1.25);
  expect(player.engine.position).toBe(1.25);
  expect(player.engine.state).toBe('playing');
  expect([current.paused, spare.paused, focus.paused]).toEqual([false, true, false]);
  expect(ctx.buffers).toHaveLength(2);
  expect(fetch).toHaveBeenCalledTimes(2);
  player.clear();
  player.engine.dispose();
});

it.each([
  ['original', '#t=3.500'],
  ['mp3_128', '&offset=3.500']
])('opens a %s replay once at the position chosen in idle', async (stream, suffix) => {
  const { player, elements, fetch, end } = await pair(false, stream);
  end(0);
  end(1);
  const plays = elements[0].plays;
  player.seek(3.5);
  expect(elements[0].src).toBe('');
  player.toggle();
  await vi.advanceTimersByTimeAsync(1);
  expect(player.engine.position).toBe(3.5);
  expect(elements[0].src.endsWith(suffix)).toBe(true);
  expect(elements[0].plays).toBe(plays + 1);
  expect(fetch).toHaveBeenCalledTimes(2);
  player.clear();
  player.engine.dispose();
});

async function replayAfterQualityChange() {
  const { player, elements, fetch, end, lower, raise } = await pair(false, 'mp3_320');
  end(0);
  end(1);
  const [current, , focus] = elements;
  current.duration = NaN;
  const plays = current.plays;
  const gestures = focus.plays;
  const head = Promise.withResolvers<Response>();
  fetch.mockReturnValueOnce(head.promise);
  lower();
  player.seek(3.5);
  player.toggle();
  expect(focus.plays).toBe(gestures + 1);
  expect(fetch.mock.calls.at(-1)).toEqual([
    expect.stringContaining('/8/stream?quality=128'),
    expect.objectContaining({ method: 'HEAD' })
  ]);
  const answer = async (kind = 'mp3_128') => {
    head.resolve(new Response(null, { headers: { 'X-Melodico-Stream': kind } }));
    await vi.advanceTimersByTimeAsync(10);
  };
  return { player, current, plays, answer, head, fetch, raise };
}

it.each([
  ['original', '#t=3.500'],
  ['mp3_128', '&offset=3.500']
])('opens one %s replay at the chosen position after a quality change', async (kind, suffix) => {
  const { player, current, plays, answer } = await replayAfterQualityChange();
  await vi.advanceTimersByTimeAsync(5000);
  expect(player.engine.state).toBe('loading');
  expect(player.engine.position).toBe(3.5);
  expect(current.src).toBe('');
  expect(current.plays).toBe(plays);
  await answer(kind);
  expect(current.src).toContain('/8/stream?quality=128');
  expect(current.src.endsWith(suffix)).toBe(true);
  expect(current.plays).toBe(plays + 1);
  player.clear();
  player.engine.dispose();
});

it('keeps a pause and the latest seek while the replay header is pending', async () => {
  const { player, current, plays, answer } = await replayAfterQualityChange();
  player.pause();
  player.seek(4.5);
  await answer();
  expect(player.engine.state).toBe('paused');
  expect(current.plays).toBe(plays);
  player.resume();
  expect(current.src.endsWith('&offset=4.500')).toBe(true);
  expect(current.plays).toBe(plays + 1);
  player.clear();
  player.engine.dispose();
});

it('ignores a replay header after a new track takes over', async () => {
  const { player, current, plays, answer } = await replayAfterQualityChange();
  player.play([first]);
  await answer();
  expect(current.src).toContain('/7/stream?quality=128');
  expect(current.plays).toBe(plays + 1);
  player.clear();
  player.engine.dispose();
});

const streamHeader = (kind: string) =>
  new Response(null, { headers: { 'X-Melodico-Stream': kind } });

it('asks again after a replay HEAD network failure, at the selected quality', async () => {
  const { player, current, plays, head, fetch, raise } = await replayAfterQualityChange();
  fetch.mockResolvedValueOnce(streamHeader('mp3_128'));
  raise();
  head.reject(new TypeError('offline'));
  await vi.advanceTimersByTimeAsync(10);
  expect(fetch.mock.calls.slice(2)).toEqual([
    [expect.stringContaining('quality=128'), expect.objectContaining({ method: 'HEAD' })],
    [expect.stringContaining('quality=128'), { signal: expect.any(AbortSignal) }]
  ]);
  expect(current.src).toContain('quality=128');
  expect(current.src.endsWith('&offset=3.500')).toBe(true);
  expect(current.plays).toBe(plays + 1);
  expect(toasts).toEqual([]);
  player.clear();
  player.engine.dispose();
});

it.each(['missing', 'refused'])(
  'keeps the position after a failed replay HEAD (%s) and lets Play retry',
  async (failure) => {
    const { player, current, plays, head, fetch } = await replayAfterQualityChange();
    const refusal = { error: { code: 'forbidden_library', message: '' } };
    const answer =
      failure === 'missing' ? new Response(null) : Response.json(refusal, { status: 403 });
    fetch.mockResolvedValueOnce(answer);
    head.resolve(answer);
    await vi.advanceTimersByTimeAsync(10);
    expect(fetch).toHaveBeenCalledTimes(4);
    expect(current.src).toBe('');
    expect(current.plays).toBe(plays);
    expect(player.engine.position).toBe(3.5);
    expect(player.engine.state).toBe('error');
    expect(toasts.map((t) => t.message)).toEqual([m.player_unplayable()]);
    fetch.mockResolvedValueOnce(streamHeader('mp3_128'));
    player.toggle();
    await vi.advanceTimersByTimeAsync(10);
    expect(current.src.endsWith('&offset=3.500')).toBe(true);
    expect(current.plays).toBe(plays + 1);
    player.clear();
    player.engine.dispose();
  }
);

it('discards a stale failed HEAD after resuming at another quality', async () => {
  const { player, current, head, fetch, raise } = await replayAfterQualityChange();
  player.pause();
  raise();
  fetch.mockResolvedValueOnce(streamHeader('original'));
  player.resume();
  head.reject(new TypeError('offline'));
  await vi.advanceTimersByTimeAsync(10);
  expect(current.src).toContain('quality=320');
  expect(current.src.endsWith('#t=3.500')).toBe(true);
  current.emit('playing');
  player.seek(5);
  await vi.advanceTimersByTimeAsync(10);
  expect(current.currentTime).toBe(5);
  expect(fetch).toHaveBeenCalledTimes(4);
  expect(toasts).toEqual([]);
  player.clear();
  player.engine.dispose();
});

it('keeps the last voice while paused and drops it only after resume and end', async () => {
  const { player, ctx, cached, end } = await pair();
  end(0);
  ctx.currentTime += 2;
  player.pause();
  await vi.advanceTimersByTimeAsync(30_000);
  expect(player.engine.state).toBe('paused');
  expect(cached(second.id)).toBe(ctx.buffers[1].buffer);
  player.resume();
  expect(ctx.buffers[2].args[1]).toBeCloseTo(2);
  expect(ctx.buffers[2].buffer).toBe(cached(second.id));
  end(2);
  expect(cached(second.id)).toBeUndefined();
  player.engine.dispose();
});

it('keeps the transition scheduled across a repeat-all wrap', async () => {
  const { player, ctx, end } = await pair();
  player.setRepeat('all');
  end(0);
  await vi.advanceTimersByTimeAsync(8500);
  expect(ctx.buffers[2].args[0]).toBeCloseTo(ctx.buffers[1].args[0] + 8);
  end(1);
  expect(player.queue.current).toEqual(first);
  expect(player.engine.state).toBe('playing');
  expect(player.engine.seam).toBe(0);
  expect(ctx.buffers[2].stopped).toBe(false);
  player.clear();
  player.engine.dispose();
});

it.each(['ended', 'error'])('drops unused decoded data on a terminal element %s', async (event) => {
  const { player, elements, cached } = await decoding();
  expect(cached(first.id)).toBeDefined();
  player.remove(1);
  if (event === 'error') elements[0].fail(3);
  else elements[0].emit('ended');
  await vi.advanceTimersByTimeAsync(0);
  expect(player.engine.state).toBe(event === 'error' ? 'error' : 'idle');
  expect(player.engine.track?.id).toBe(first.id);
  expect(cached(first.id)).toBeUndefined();
  expect(elements[1].src).toBe('');
  player.clear();
  player.engine.dispose();
});

it('flushes before sign-out and closes both playing and scheduled sources', async () => {
  const { player, ctx, elements, cached } = await pair();
  const fetch = vi.fn(async () => new Response(null, { status: 204 }));
  const sync = new QueueSync(player, { fetch });
  const flush = sync.flush();
  player.engine.stop();
  await flush;
  player.engine.dispose();
  expect(fetch).toHaveBeenCalledOnce();
  expect(ctx.state).toBe('closed');
  expect(ctx.buffers.every((source) => source.stopped)).toBe(true);
  expect(cached(first.id)).toBeUndefined();
  expect(cached(second.id)).toBeUndefined();
  expect(elements.every((audio) => audio.paused && !audio.src)).toBe(true);
  expect(vi.getTimerCount()).toBe(0);
});
