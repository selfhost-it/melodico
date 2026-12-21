import { afterEach, expect, it, vi } from 'vitest';
import { AudioFocus } from './audio-focus';
import { FakeAudio } from './fake-audio';
import { FakeAudioContext } from './fake-context';
import { fixture, first, second } from './engine-fixture';
import { OFF } from './playback';

afterEach(() => {
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

it('requests playback, reuses local silence and releases the session and URL', async () => {
  const audio = new FakeAudio();
  const audioSession = { type: 'auto' };
  vi.stubGlobal('navigator', { audioSession });
  const lost = vi.fn();
  const focus = new AudioFocus(lost, () => audio as unknown as HTMLAudioElement);
  focus.playback();
  focus.start();
  expect(audioSession.type).toBe('playback');
  expect(focus.active).toBe(true);
  const url = audio.src;
  const response = await fetch(url);
  expect(response.headers.get('Content-Type')).toBe('audio/wav');
  const bytes = new Uint8Array(await response.arrayBuffer());
  expect(new TextDecoder().decode(bytes.subarray(0, 4))).toBe('RIFF');
  expect(bytes.subarray(44).every((v) => v === 0)).toBe(true);
  focus.pause();
  audio.emit('pause');
  expect(lost).not.toHaveBeenCalled();
  expect(audioSession.type).toBe('auto');
  focus.start();
  expect(audio.src).toBe(url);
  focus.dispose();
  expect(audio.paused).toBe(true);
  expect(audio.src).toBe('');
  await expect(fetch(url)).rejects.toThrow();
});

async function decodedMusic() {
  vi.useFakeTimers();
  const { engine, audios } = fixture();
  const context = new FakeAudioContext();
  const player = engine({
    context: context.create,
    fetch: async () => new Response('audio'),
    playback: () => ({ ...OFF, gapless: true })
  });
  player.play(first);
  player.next = second;
  const [stream, , loop] = audios;
  stream.emit('playing');
  stream.at(0.25);
  await vi.advanceTimersByTimeAsync(10);
  stream.at(0.5);
  context.currentTime = 0.4;
  vi.advanceTimersByTime(410);
  expect(player.mode).toBe('buffer');
  expect(stream.paused).toBe(true);
  expect(loop.paused).toBe(false);
  return { player, loop, context };
}

it('resumes interrupted music exactly once when Android restarts the loop', async () => {
  const { player, loop, context } = await decodedMusic();
  const [when, offset] = context.buffers[0].args;
  const position = offset + context.currentTime - when;
  loop.pause();
  loop.emit('pause');
  expect(player.state).toBe('paused');
  expect(context.buffers[0].stopped).toBe(true);
  await loop.play();
  loop.emit('play');
  loop.emit('playing');
  expect(player.state).toBe('playing');
  expect(context.buffers).toHaveLength(2);
  expect(context.buffers[1].args[1]).toBeCloseTo(position);
  expect(loop.paused).toBe(false);
  player.next = null;
  context.buffers.at(-1)?.onended!();
  expect(loop.paused).toBe(true);
  player.dispose();
});

it.each([true, false])('honors a user pause (interrupted = %s)', async (interrupted) => {
  const { player, loop, context } = await decodedMusic();
  if (interrupted) {
    loop.pause();
    loop.emit('pause');
  }
  player.pause();
  await loop.play();
  loop.emit('playing');
  expect(loop.paused).toBe(true);
  expect(player.state).toBe('paused');
  expect(context.buffers).toHaveLength(1);
  player.dispose();
});

it('keeps the stream if the loop cannot play', async () => {
  const { engine, audios } = fixture();
  const context = new FakeAudioContext();
  const player = engine({ context: context.create, playback: () => ({ ...OFF, gapless: true }) });
  player.play(first);
  player.next = second;
  audios[0].emit('playing');
  audios[2].fail(4);
  audios[0].at(190);
  expect(audios[1].src).toContain('/8/');
  expect(player.state).toBe('playing');
  player.stop();
  expect(audios[2].paused).toBe(true);
  player.dispose();
});
