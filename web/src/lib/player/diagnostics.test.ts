import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { connectMeter } from '../diagnostics/active';
import { PlaybackMeter } from '../diagnostics/meter';
import { first, second, fixture } from './engine-fixture';
import { FakeAudioContext, fakeBuffer } from './fake-context';
import { pair } from './player-buffer-fixture';
import { OFF } from './playback';

let meter: PlaybackMeter;
beforeEach(() => {
  vi.useFakeTimers();
  meter = new PlaybackMeter(() => Date.now() / 1000);
  connectMeter(() => meter);
  setInterval(() => meter.sample(), 250);
});

afterEach(() => {
  connectMeter();
  vi.restoreAllMocks();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

it('ignores a stalled event, excludes seeks and counts progress without another playing event', async () => {
  const { engine, audios } = fixture();
  const player = engine();
  player.play(first);
  const [audio] = audios;
  audio.emit('playing');
  audio.at(1);
  vi.advanceTimersByTime(250);
  audio.emit('stalled');
  audio.at(1.25);
  vi.advanceTimersByTime(250);
  player.seek(80);
  await vi.advanceTimersByTimeAsync(1500);
  audio.emit('waiting');
  audio.at(80.25);
  vi.advanceTimersByTime(250);
  player.pause();
  vi.advanceTimersByTime(3000);
  player.resume();
  audio.at(80.5);
  vi.advanceTimersByTime(250);
  player.stop();
  vi.advanceTimersByTime(2000);
  expect(meter.media.music).toMatchObject({
    start_attempts: 2,
    start_result: { success: 2 },
    resume_start_seconds: { sum: 0.25 },
    seek_seconds: { sum: 1.75 },
    playing_seconds: 0.25,
    rebuffer_events: 0
  });
});

it.each([true, false])(
  'tracks just one voice across decoder and spare reads (decode %s)',
  async (decoded) => {
    const { engine, audios } = fixture();
    const context = new FakeAudioContext();
    context.decodeAudioData = async () => {
      if (!decoded) throw new Error('synthetic');
      return fakeBuffer(8);
    };
    const fetch = vi.fn(async () => new Response('audio'));
    const player = engine({
      context: context.create,
      fetch,
      playback: () => ({ ...OFF, gapless: true })
    });
    player.play({ ...first, duration_ms: 8000 });
    player.next = { ...second, duration_ms: 8000 };
    audios[0].emit('playing');
    audios[0].at(0.25);
    await vi.advanceTimersByTimeAsync(10);
    audios[0].at(0.5);
    context.currentTime = 0.4;
    await vi.advanceTimersByTimeAsync(510);
    expect(fetch).toHaveBeenCalled();
    expect(player.mode).toBe(decoded ? 'buffer' : 'element');
    expect(meter.music.buffer_samples > 0).toBe(decoded);
    expect(meter.media.music).toMatchObject({
      start_attempts: 1,
      start_result: { success: 1 },
      fatal_errors: 0
    });
    player.stop();
  }
);

it('times the incoming track only during crossfade', () => {
  const { engine, audios } = fixture();
  const context = new FakeAudioContext();
  const player = engine({ context: context.create, playback: () => ({ ...OFF, crossfade: 3 }) });
  player.play({ ...first, album_id: 1 });
  player.next = { ...second, album_id: 2 };
  audios[0].emit('playing');
  audios[0].at(182);
  vi.advanceTimersByTime(250);
  audios[1].readyState = 4;
  audios[0].at(196.875);
  vi.advanceTimersByTime(125);
  audios[0].at(197.25);
  vi.advanceTimersByTime(250);
  expect(meter.media.music.start_seconds.count).toBe(1);
  audios[1].at(0.25);
  vi.advanceTimersByTime(250);
  expect(meter.media.music.transition_seconds).toEqual({ count: 1, sum: 0.375 });
  player.stop();
});

it('keeps one recovery across network loss and Retry-After', async () => {
  vi.stubGlobal('navigator', { onLine: true });
  const { engine, audios } = fixture();
  let requests = 0;
  const player = engine({
    fetch: async () => {
      if (++requests === 1) throw new Error('offline');
      if (requests === 2)
        return Response.json(
          { error: { code: 'transcode_busy' } },
          { status: 503, headers: { 'Retry-After': '5' } }
        );
      return new Response('audio', { headers: { 'X-Melodico-Stream': 'original' } });
    }
  });
  player.play(first);
  audios[0].emit('playing');
  audios[0].at(2);
  vi.advanceTimersByTime(250);
  audios[0].fail(2);
  await vi.advanceTimersByTimeAsync(6000);
  expect(requests).toBe(3);
  audios[0].at(2.25);
  vi.advanceTimersByTime(250);
  expect(meter.media.music).toMatchObject({
    start_attempts: 1,
    rebuffer_events: 1,
    recovery_attempts: 1,
    recovery_result: { success: 1 },
    recovery_seconds: { sum: 6.25 }
  });
  player.stop();
});

it('measures a replay from the cue after the final decoded track ends', async () => {
  const { player, elements, end } = await pair();
  end(0);
  end(1);
  expect(player.engine.position).toBe(8);
  player.resume();
  elements[0].emit('playing');
  elements[0].at(0.25);
  vi.advanceTimersByTime(250);
  meter.sample();
  expect(meter.media.music.resume_start_seconds.count).toBe(1);
  player.clear();
  player.engine.dispose();
});

it('records a policy refusal as a failed music start', async () => {
  const { engine, audios } = fixture();
  const player = engine();
  audios[0].playResult = async () => {
    throw new DOMException('', 'NotAllowedError');
  };
  player.play(first);
  await Promise.resolve();
  expect(player.state).toBe('paused');
  expect(meter.media.music).toMatchObject({
    start_attempts: 1,
    start_result: { failed: 1, cancelled: 0 },
    fatal_errors: 1
  });
  player.stop();
});

it.each(['AbortError', 'NotAllowedError'])(
  'ignores a late %s on a reused music element',
  async (name) => {
    const { engine, audios } = fixture();
    const player = engine();
    const original = Promise.withResolvers<void>();
    audios[0].playResult = () => original.promise;
    player.play(first);
    audios[0].playResult = async () => {};
    player.play(second);
    original.reject(new DOMException('', name));
    await Promise.resolve();
    expect(player.state).toBe('loading');
    audios[0].emit('playing');
    audios[0].at(0.25);
    vi.advanceTimersByTime(250);
    expect(meter.media.music).toMatchObject({
      start_attempts: 2,
      start_result: { failed: 0, success: 1, cancelled: 1 },
      fatal_errors: 0
    });
    player.stop();
  }
);
