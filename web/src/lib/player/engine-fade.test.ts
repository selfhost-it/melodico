import { afterEach, expect, it, vi } from 'vitest';
import { first, second, fixture } from './engine-fixture';
import { FakeAudioContext, fakeBuffer } from './fake-context';
import { OFF } from './playback';

afterEach(() => vi.useRealTimers());

function start(album_id = 2) {
  vi.useFakeTimers();
  const context = new FakeAudioContext();
  const { engine, audios, advanced } = fixture();
  const player = engine({ context: context.create, playback: () => ({ ...OFF, crossfade: 3 }) });
  player.play({ ...first, album_id: 1 });
  player.next = { ...second, album_id };
  audios[0].emit('playing');
  audios[0].at(182);
  audios[0].at(196.875);
  return { context, player, audios, advanced };
}

it('advances on the unrounded clock, ramps at playing, then releases the old stream', () => {
  const { context, player, audios, advanced } = start();
  vi.advanceTimersByTime(124);
  expect(advanced).toEqual([]);
  vi.advanceTimersByTime(1);
  expect(player.track?.id).toBe(second.id);
  expect(advanced).toEqual([player.track]);
  expect(audios[1].paused).toBe(false);
  const [, a, b] = context.gains;
  expect(a.curves).toEqual([]);
  context.currentTime = 197.05;
  audios[1].emit('playing');
  audios[0].emit('ended');
  expect(player.state).toBe('playing');
  for (const node of [a, b]) expect(node.curves[0]).toMatchObject({ at: 197.05, seconds: 3 });
  const x = a.curves[0].values,
    y = b.curves[0].values;
  expect([x[0], x[63], y[0], y[63]]).toEqual([1, 0, 0, 1]);
  expect(x[32] ** 2 + y[32] ** 2).toBeCloseTo(1);
  vi.advanceTimersByTime(3199);
  expect(audios[0].src).not.toBe('');
  vi.advanceTimersByTime(1);
  expect(audios[0].src).toBe('');
});

it.each(['skip', 'pause'] as const)('ends the overlap on %s', (command) => {
  const { player, audios, context } = start();
  vi.advanceTimersByTime(125);
  audios[1].emit('playing');
  player[command]();
  expect(audios[0].src).toBe('');
  expect(context.gains[2].curves).toEqual([]);
  expect(context.gains[2].gain.value).toBe(1);
});

it('waits for ended within an album', () => {
  const { audios, advanced } = start(1);
  vi.advanceTimersByTime(4000);
  expect(advanced).toEqual([]);
  audios[0].emit('ended');
  expect(advanced).toHaveLength(1);
});

it('recovers when a seek resumes with data but without a second playing event', () => {
  const { player, audios } = start();
  audios[0].emit('waiting');
  audios[0].at(196.9375);
  vi.advanceTimersByTime(63);
  expect(player.track?.id).toBe(second.id);
});

async function decodedFade(fail = false) {
  vi.useFakeTimers();
  const ctx = new FakeAudioContext();
  ctx.decodeAudioData = async () => fakeBuffer(8);
  const { engine, audios, advanced } = fixture();
  const player = engine({
    context: ctx.create,
    playback: () => ({ ...OFF, gapless: true, crossfade: 3 }),
    fetch: async (input) =>
      new Response('audio', { status: fail && String(input).includes('/9/') ? 503 : 200 })
  });
  player.play({ ...first, duration_ms: 8000, album_id: 1 });
  player.next = { ...second, duration_ms: 8000, album_id: 1 };
  audios[0].emit('playing');
  audios[0].at(0.25);
  await vi.advanceTimersByTimeAsync(10);
  audios[0].at(0.5);
  ctx.currentTime = 0.4;
  await vi.advanceTimersByTimeAsync(410);
  const [, b] = ctx.buffers;
  ctx.currentTime = b.args[0];
  ctx.buffers[0].onended!();
  player.next = { id: 9, duration_ms: 8000, album_id: 2 };
  await vi.advanceTimersByTimeAsync(8100);
  return { ctx, player, advanced, audios, b };
}

it('starts decoded voices and both ramps on the audio clock, promoting at the overlap', async () => {
  const { ctx, player, advanced, b } = await decodedFade();
  const when = b.args[0] + 5;
  const c = ctx.buffers[2];
  expect(c.args).toEqual([when, 0, 8]);
  for (const gain of ctx.gains.slice(-2))
    expect(gain.curves[0]).toMatchObject({ at: when, seconds: 3 });
  expect(advanced).toHaveLength(1);
  ctx.currentTime = when;
  vi.advanceTimersByTime(5100);
  expect(player.track?.id).toBe(9);
  expect(player.seam).toBeCloseTo(-3000);
  expect(advanced).toHaveLength(2);
  expect(b.stopped).toBe(false);
  ctx.currentTime += 3;
  b.onended!();
  expect(player.track?.id).toBe(9);
  expect(c.stopped).toBe(false);
});

it('prepares an element and clocks the outgoing ramp when decoding fails', async () => {
  const { ctx, player, b, audios } = await decodedFade(true);
  ctx.currentTime = b.args[0] + 4.875;
  vi.advanceTimersByTime(250);
  expect(ctx.gains.at(-1)?.curves[0].at).toBeCloseTo(b.args[0] + 5);
  ctx.currentTime = b.args[0] + 5;
  vi.advanceTimersByTime(150);
  expect(player.track?.id).toBe(9);
  expect(player.mode).toBe('element');
  expect(audios[1].paused).toBe(false);
  expect(b.stopped).toBe(false);
  audios[1].emit('playing');
  expect(ctx.gains[2].curves.at(-1)?.seconds).toBe(3);
  player.pause();
  expect(b.stopped).toBe(true);
});

it('restores the outgoing gain when the queued fade is removed', async () => {
  const { ctx, player, b } = await decodedFade();
  player.next = null;
  expect(ctx.buffers[2].stopped).toBe(true);
  expect(ctx.gains.at(-2)?.curves).toEqual([]);
  expect(ctx.gains.at(-2)?.gain.value).toBe(1);
  expect(b.stopped).toBe(false);
});

it('applies a normalization change during an overlap on the next position update', () => {
  vi.useFakeTimers();
  const context = new FakeAudioContext();
  const { engine, audios } = fixture();
  const prefs = { ...OFF, crossfade: 3 };
  const player = engine({ context: context.create, playback: () => prefs });
  player.play({ ...first, album_id: 1 });
  player.next = {
    ...second,
    album_id: 2,
    replay_gain: { track_gain: -6.02, track_peak: null, album_gain: null, album_peak: null }
  };
  audios[0].emit('playing');
  audios[0].at(196.875);
  vi.advanceTimersByTime(125);
  audios[1].emit('playing');
  prefs.gain = 'track';
  audios[1].at(0.25);
  expect(player.gain).toBeCloseTo(0.5, 3);
  expect(context.gains[2].targets).toEqual([[player.gain, 0, 0.02]]);
});
