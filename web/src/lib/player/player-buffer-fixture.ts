import { expect, vi } from 'vitest';
import { Decoder } from './decoder';
import { FakeAudio } from './fake-audio';
import { FakeAudioContext, fakeBuffer } from './fake-context';
import { OFF } from './playback';
import { Player } from './player.svelte';

export const first = { id: 7, duration_ms: 8000, title: 'A' };
export const second = { id: 8, duration_ms: 8000, title: 'B' };

export async function decoding(repeat = false, stream = 'original') {
  vi.useFakeTimers();
  vi.stubGlobal('addEventListener', vi.fn());
  const load = vi.spyOn(Decoder.prototype, 'load');
  const ctx = new FakeAudioContext();
  ctx.decodeAudioData = async () => fakeBuffer(8);
  const elements: FakeAudio[] = [];
  const fetch = vi.fn<typeof globalThis.fetch>(
    async () => new Response('audio', { headers: { 'X-Melodico-Stream': stream } })
  );
  let quality: '320' | '128' = '320';
  const player = new Player({
    context: ctx.create,
    quality: () => quality,
    create: () => {
      const audio = new FakeAudio();
      elements.push(audio);
      return audio as unknown as HTMLAudioElement;
    },
    fetch,
    storage: { getItem: () => null, setItem: () => {} },
    playback: () => ({ ...OFF, gapless: true })
  });
  if (repeat) player.setRepeat('one');
  player.play([first, second]);
  elements[0].emit('playing');
  elements[0].at(0.25);
  await vi.advanceTimersByTimeAsync(10);
  const decoder = load.mock.contexts[0] as Decoder;
  const cached = (id: number) => {
    const url = load.mock.calls.find(([track]) => track.id === id)?.[1];
    return url && decoder.get(url)?.buffer;
  };
  return {
    player,
    ctx,
    elements,
    fetch,
    cached,
    lower: () => (quality = '128'),
    raise: () => (quality = '320')
  };
}

export async function pair(repeat = false, stream = 'original') {
  const started = await decoding(repeat, stream);
  const { player, ctx, elements } = started;
  elements[0].at(0.5);
  ctx.currentTime = 0.4;
  await vi.advanceTimersByTimeAsync(410);
  expect(player.engine.mode).toBe('buffer');
  expect(ctx.buffers).toHaveLength(2);

  function end(index: number) {
    const source = ctx.buffers[index];
    ctx.currentTime = source.args[0] + source.args[2];
    source.onended!();
    expect(source.connections).toHaveLength(0);
  }
  return { ...started, end };
}
