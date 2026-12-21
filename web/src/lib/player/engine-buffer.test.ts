import { it, expect, vi, afterEach } from 'vitest';
import { fixture, first, second } from './engine-fixture';
import { FakeAudioContext } from './fake-context';
import { OFF } from './playback';

afterEach(() => {
  vi.useRealTimers();
});
function playing(gapless = true) {
  vi.useFakeTimers();
  const ctx = new FakeAudioContext();
  const { engine, audios, advanced } = fixture();
  const fetch = vi.fn(async () => new Response('audio'));
  const player = engine({
    context: ctx.create,
    fetch,
    playback: () => ({ ...OFF, gain: 'album', gapless })
  });
  player.play(first);
  player.next = second;
  audios[0].emit('playing');
  audios[0].at(0.25);
  return { ctx, player, audios, fetch, advanced };
}

it('hands over once, then handles transport and volume on the decoded track', async () => {
  const { ctx, player, audios, fetch } = playing();
  await vi.advanceTimersByTimeAsync(1);
  audios[0].at(0.5);
  ctx.currentTime = 0.31;
  vi.advanceTimersByTime(310);
  expect(player.mode).toBe('buffer');
  expect(audios[0].src).toBe('');
  player.pause();
  expect(ctx.buffers[0].stopped).toBe(true);
  player.resume();
  player.seek(25);
  await vi.advanceTimersByTimeAsync(1);
  expect(ctx.buffers.at(-1)?.args[1]).toBe(25);
  expect(fetch).toHaveBeenCalledTimes(1);
  player.setVolume(0.4);
  expect(ctx.gains[0].gain.value).toBe(0.4);
  player.setMuted(true);
  expect(ctx.gains[0].gain.value).toBe(0);
  ctx.buffers.at(-1)?.onended!();
  expect(player.mode).toBe('element');
  expect(player.track?.id).toBe(second.id);
});
it('does not request a buffer without gapless', () => {
  const { fetch } = playing(false);
  expect(fetch).not.toHaveBeenCalled();
});
it('waits for playback, the audio clock and enough time before the end', async () => {
  const { ctx, player, audios } = playing();
  await vi.advanceTimersByTimeAsync(1);
  const audio = audios[0];
  audio.emit('waiting');
  audio.emit('timeupdate');
  player.pause();
  audio.at(2);
  player.resume();
  audio.emit('playing');
  ctx.state = 'suspended';
  audio.at(3);
  ctx.state = 'running';
  audio.at(198);
  expect(ctx.buffers).toHaveLength(0);
  audio.at(4);
  expect(ctx.buffers).toHaveLength(1);
  player.pause();
  expect(ctx.buffers[0].stopped).toBe(true);
});
