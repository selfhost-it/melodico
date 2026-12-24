import { afterEach, expect, it, vi } from 'vitest';
import { first, second, fixture } from './engine-fixture';
import { FakeAudioContext, fakeBuffer } from './fake-context';
import { OFF } from './playback';

afterEach(() => {
  vi.useRealTimers();
});

function playing(stalled?: number) {
  vi.useFakeTimers();
  const { engine, audios } = fixture();
  const context = new FakeAudioContext();
  context.decodeAudioData = async () => fakeBuffer(8);
  const a = { ...first, duration_ms: 8000 };
  const b = { ...second, duration_ms: 8000 };
  let quality: '320' | '128' = '320';
  const fetch = vi.fn<typeof globalThis.fetch>(async (url, init) => {
    if (stalled && String(url).includes('/' + stalled + '/'))
      await new Promise((_, reject) => init!.signal!.addEventListener('abort', () => reject()));
    return new Response('audio');
  });
  const player = engine({
    context: context.create,
    quality: () => quality,
    playback: () => ({ ...OFF, gapless: true }),
    fetch
  });
  player.play(a);
  player.next = b;
  const [stream, spare] = audios;
  stream.emit('playing');
  stream.at(0.25);
  return { player, context, a, b, stream, spare, fetch, lower: () => (quality = '128') };
}

it('aborts a pending handover and releases the spare when the queue shrinks', async () => {
  const { player, a, b, spare, fetch } = playing(7);
  await vi.advanceTimersByTimeAsync(10);
  expect(spare.src).toContain('/8/');
  player.next = null;
  expect(spare.src).toBe('');
  expect(fetch.mock.calls[0][1]?.signal?.aborted).toBe(true);
  await vi.advanceTimersByTimeAsync(10);
  expect(fetch).toHaveBeenCalledOnce();
  expect(player['decoded'].has(a)).toBe(false);
  expect(player['decoded'].has(b)).toBe(false);
  expect(player.state).toBe('playing');
  player.stop();
});

it('drops both old preloads on a queue edit without waiting for a timeupdate', async () => {
  const { player, spare, fetch } = playing(8);
  await vi.advanceTimersByTimeAsync(10);
  expect(fetch).toHaveBeenCalledTimes(2);
  player.next = { ...second, id: 9 };
  expect(spare.src).toBe('');
  expect(fetch.mock.calls[1][1]?.signal?.aborted).toBe(true);
  player.stop();
});

it('keeps the active quality and replaces both preloads on a quality change', async () => {
  const { player, lower, stream, spare, fetch } = playing(8);
  await vi.advanceTimersByTimeAsync(10);
  lower();
  stream.at(0.5);
  await vi.advanceTimersByTimeAsync(10);
  expect(stream.src).toContain('quality=320');
  expect(spare.src).toContain('quality=128');
  expect(fetch.mock.calls[1][1]?.signal?.aborted).toBe(true);
  expect(fetch.mock.calls[2][0]).toContain('/8/stream?quality=128');
  player.stop();
});

it('never promotes stale scheduled PCM when quality changes just before ended', async () => {
  const { player, lower, stream, context } = playing();
  await vi.advanceTimersByTimeAsync(10);
  stream.at(0.5);
  context.currentTime = 0.4;
  await vi.advanceTimersByTimeAsync(410);
  const [current, next] = context.buffers;
  expect(next.stopped).toBe(false);
  lower();
  context.currentTime = next.args[0];
  current.onended!();
  expect(next.stopped).toBe(true);
  expect(player.mode).toBe('element');
  expect(stream.src).toContain('/8/stream?quality=128');
  player.stop();
});

it('waits for a free stream before decoding the next short track', async () => {
  const { player, stream, spare, context, fetch } = playing();
  // Both elements start loading again before the first decode finishes.
  stream.networkState = spare.networkState = 2;
  await vi.advanceTimersByTimeAsync(10);
  expect(fetch).toHaveBeenCalledOnce();
  expect(spare.src).toContain('/8/');
  stream.networkState = 1;
  stream.at(0.5);
  await vi.advanceTimersByTimeAsync(10);
  expect(fetch).toHaveBeenCalledTimes(2);
  context.currentTime = 0.4;
  await vi.advanceTimersByTimeAsync(410);
  const [current, next] = context.buffers;
  expect(next.args[0]).toBe(current.args[0] + current.args[2]);
  player.stop();
});

it('reserves the slot for the new spare when quality changes during handover', async () => {
  const { player, lower, stream, spare, fetch } = playing(8);
  await vi.advanceTimersByTimeAsync(10);
  expect(fetch).toHaveBeenCalledTimes(2);
  stream.networkState = 2;
  lower();
  stream.at(0.5);
  spare.networkState = 2;
  await vi.advanceTimersByTimeAsync(10);
  expect(fetch.mock.calls[1][1]?.signal?.aborted).toBe(true);
  expect(spare.src).toContain('/8/stream?quality=128');
  expect(fetch).toHaveBeenCalledTimes(2);
  spare.networkState = 1;
  stream.at(0.6);
  await vi.advanceTimersByTimeAsync(10);
  expect(fetch).toHaveBeenCalledTimes(3);
  expect(fetch.mock.calls[2][0]).toContain('/8/stream?quality=128');
  player.stop();
});

it.each(['quality', 'queue'])(
  'releases the current decode before reloading the spare on a %s change',
  async (change) => {
    const { player, lower, stream, spare, fetch } = playing(7);
    await vi.advanceTimersByTimeAsync(10);
    const signal = fetch.mock.calls[0][1]!.signal!;
    expect(signal.aborted).toBe(false);
    expect(spare.src).toContain('/8/stream?quality=320');
    stream.networkState = 2;
    if (change === 'quality') lower();
    else player.next = { ...second, id: 9 };
    stream.at(0.5);
    expect(signal.aborted).toBe(true);
    expect(spare.src).toContain(
      change === 'quality' ? '/8/stream?quality=128' : '/9/stream?quality=320'
    );
    spare.networkState = 2;
    stream.at(0.75);
    await vi.advanceTimersByTimeAsync(10);
    expect(fetch).toHaveBeenCalledOnce();
    stream.emit('ended');
    expect(spare.paused).toBe(false);
    player.stop();
  }
);

it.each([155, 100])(
  'releases an active spare before decoding after seeking back to %i s',
  async (at) => {
    vi.useFakeTimers();
    const { engine, audios } = fixture();
    const downloads: { url: string; spare: string }[] = [];
    const player = engine({
      context: new FakeAudioContext().create,
      playback: () => ({ ...OFF, gapless: true }),
      fetch: async (url, init) => {
        if (init?.method !== 'HEAD') downloads.push({ url: String(url), spare: audios[1].src });
        return new Response('audio', { headers: { 'X-Melodico-Stream': 'original' } });
      }
    });
    const [stream, spare] = audios;
    player.cue(first, 190);
    player.next = second;
    await vi.advanceTimersByTimeAsync(10);
    player.resume();
    stream.emit('playing');
    stream.at(190);
    expect(spare.src).toContain('/8/');
    expect(downloads).toEqual([]);

    stream.networkState = spare.networkState = 2;
    player.seek(at);
    await vi.advanceTimersByTimeAsync(10);
    stream.emit('timeupdate');
    await vi.advanceTimersByTimeAsync(10);
    expect(player.position).toBe(at);
    expect(downloads[0]).toEqual({ url: expect.stringContaining('/7/'), spare: '' });
    if (at === 155) {
      expect(downloads[1]).toEqual({ url: expect.stringContaining('/8/'), spare: '' });
    }
    expect(downloads).toHaveLength(at === 155 ? 2 : 1);
    player.stop();
  }
);
