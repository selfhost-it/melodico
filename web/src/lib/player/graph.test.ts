import { expect, it, vi } from 'vitest';
import { Graph } from './graph';
import { FakeAudioContext } from './fake-context';

it('routes each element just once, after the context starts', () => {
  const context = new FakeAudioContext();
  context.state = 'suspended';
  const audio = {} as HTMLMediaElement;
  const graph = new Graph(() => graph.voice(audio), context.create);
  graph.unlock();
  expect(graph.voice(audio)).toBeUndefined();
  expect(context.sources.size).toBe(0);
  context.state = 'running';
  context.onstatechange!();
  const node = graph.voice(audio);
  expect(node).toBeDefined();
  expect(graph.voice(audio)).toBe(node);
  expect(context.sources.get(audio)?.connections).toEqual([node]);
  expect(context.gains[1].connections).toEqual([graph.output]);
  expect(context.gains[0].connections).toEqual([context.destination]);
});

it('keeps elements independent when Web Audio is unavailable', () => {
  const ready = vi.fn();
  const graph = new Graph(ready, () => {
    throw new Error('unsupported');
  });
  graph.unlock();
  expect(ready).not.toHaveBeenCalled();
  expect(graph.context).toBeUndefined();
});
