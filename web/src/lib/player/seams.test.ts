import { it, expect, vi, afterEach } from 'vitest';
import { FakeAudioContext, fakeBuffer } from './fake-context';
import { Graph } from './graph';
import { Seams } from './seams';
import { BufferAudio } from './buffer-audio';
import { first, second } from './engine-fixture';

afterEach(() => {
  vi.useRealTimers();
});
it('schedules on the audio clock and can discard or take the scheduled voice', () => {
  vi.useFakeTimers();
  const ctx = new FakeAudioContext();
  const graph = new Graph(() => {}, ctx.create);
  graph.unlock();
  const seams = new Seams(graph);
  const make = (track: typeof first) => {
    const gain = graph.gain();
    return {
      track,
      gain,
      audio: new BufferAudio(ctx.create(), fakeBuffer(8), gain),
      offset: 0,
      retried: false
    };
  };
  const a = make(first),
    b = make(second);
  a.audio.startAt(1.25, 2);
  seams.schedule(a, b, 0.5);
  expect(ctx.buffers[1].args).toEqual([7.25, 0, 8]);
  seams.cancel();
  expect(ctx.buffers[1].stopped).toBe(true);
  expect(seams.take()).toBeUndefined();
  a.audio.pause();
  a.audio.currentTime = 4;
  ctx.currentTime = 6.125;
  void a.audio.play();
  const c = make(second);
  seams.schedule(a, c, 1);
  expect(ctx.buffers.at(-1)?.args[0]).toBe(10.125);
  expect(seams.take()?.voice).toBe(c);
  seams.cancel();
  expect(ctx.buffers.at(-1)?.stopped).toBe(false);
});
