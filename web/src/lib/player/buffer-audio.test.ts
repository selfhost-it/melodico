import { expect, vi, it, afterEach } from 'vitest';
import { BufferAudio } from './buffer-audio';
import { FakeAudioContext, fakeBuffer } from './fake-context';
afterEach(() => {
  vi.useRealTimers();
});
function setup() {
  vi.useFakeTimers();
  const ctx = new FakeAudioContext();
  const context = ctx.create();
  const audio = new BufferAudio(context, fakeBuffer(8), context.createGain(), 0.1, 7.8);
  return { ctx, audio };
}
it('schedules a slice at the exact sample', () => {
  const { ctx, audio } = setup();
  audio.startAt(2.375, 1.2);
  expect(ctx.buffers[0].args).toEqual([2.375, 1.3, 6.6]);
  expect(audio.endsAt).toBe(8.975);
  expect(audio.currentTime).toBe(1.2);
  audio.removeAttribute('src');
  expect(ctx.buffers[0].stopped).toBe(true);
});
it('recreates sources on resume and seek, reports progress and ends once', async () => {
  const { ctx, audio } = setup();
  const events: string[] = [];
  for (const type of ['playing', 'pause', 'timeupdate', 'ended'])
    audio.addEventListener(type, () => events.push(type));
  await audio.play();
  ctx.currentTime = 1;
  vi.advanceTimersByTime(250);
  audio.pause();
  ctx.currentTime = 3;
  expect(audio.currentTime).toBe(1);
  expect(events).toEqual(['playing', 'timeupdate', 'pause']);
  await audio.play();
  expect(ctx.buffers[1].args[1]).toBe(1.1);
  audio.currentTime = 5;
  expect(ctx.buffers[1].stopped).toBe(true);
  expect(ctx.buffers[2].args[1]).toBe(5.1);
  ctx.buffers[2].onended!();
  expect(audio.ended).toBe(true);
  expect(audio.currentTime).toBe(7.8);
  expect(events.at(-1)).toBe('ended');
});
