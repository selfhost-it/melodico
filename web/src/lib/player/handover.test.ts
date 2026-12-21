import { it, expect, vi } from 'vitest';
import { quietest, handover } from './handover';
import { FakeAudioContext, fakeBuffer } from './fake-context';
import { FakeAudio } from './fake-audio';
import { Graph } from './graph';
import { slot } from './slot';
import { BufferAudio } from './buffer-audio';

it('aligns the new voice to the quietest 30 ms using both clocks', () => {
  vi.useFakeTimers();
  try {
    const ctx = new FakeAudioContext();
    ctx.currentTime = 20;
    const graph = new Graph(() => {}, ctx.create);
    graph.unlock();
    const old = slot(new FakeAudio() as unknown as HTMLAudioElement);
    old.offset = 2;
    old.audio.currentTime = 1;
    old.gain = graph.voice(old.audio);
    const buffer = fakeBuffer(10);
    buffer.getChannelData(0).fill(1).fill(0, 4500, 4530);
    expect(quietest(buffer, 3.2, 8)).toBeCloseTo(4.5);
    const gain = graph.gain();
    const voice = {
      audio: new BufferAudio(ctx.create(), buffer, gain),
      gain,
      offset: 0,
      track: null,
      retried: false
    };
    const done = vi.fn();
    const cancel = handover(graph, old, voice, buffer, 0.5, done);
    expect(ctx.buffers[0].args).toEqual([21.5, 4.5, 5.5]);
    const [outgoing, incoming] = ctx.gains.slice(1).map((node) => node.curves[0]);
    for (const ramp of [outgoing, incoming])
      expect(ramp).toMatchObject({ at: 21.5, seconds: 0.03 });
    // The browser interpolates linearly between each pair of samples.
    expect(Array.from(outgoing.values)).toEqual([0.5, 0]);
    expect(Array.from(incoming.values)).toEqual([0, 0.5]);
    cancel();
    vi.advanceTimersByTime(2000);
    expect(ctx.buffers[0].stopped).toBe(true);
    expect(done).not.toHaveBeenCalled();
  } finally {
    vi.useRealTimers();
  }
});
