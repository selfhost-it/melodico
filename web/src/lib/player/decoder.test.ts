import { expect, vi, it } from 'vitest';
import { Decoder } from './decoder';
import { first, second, settle } from './engine-fixture';
import { FakeAudioContext } from './fake-context';
it('rejects long tracks without a request', async () => {
  const fetch = vi.fn();
  const decoder = new Decoder(new FakeAudioContext().create(), fetch);
  expect(await decoder.load({ ...first, duration_ms: 660000 }, 'long')).toBeNull();
  expect(fetch).not.toHaveBeenCalled();
});
it('aborts oversized responses', async () => {
  let signal: AbortSignal | null | undefined;
  const decoder = new Decoder(new FakeAudioContext().create(), async (_, init) => {
    signal = init?.signal;
    return new Response('large', { headers: { 'Content-Length': String(300 * 1024 * 1024) } });
  });
  expect(await decoder.load(first, 'large')).toBeNull();
  expect(signal?.aborted).toBe(true);
});
it('remembers a failed decode', async () => {
  const ctx = new FakeAudioContext();
  ctx.decodeAudioData = vi.fn().mockRejectedValue(new Error('codec'));
  const decoder = new Decoder(ctx.create(), async () => new Response('invalid'));
  expect(await decoder.load(first, 'a')).toBeNull();
  expect(await decoder.load(first, 'a')).toBeNull();
  expect(ctx.decodeAudioData).toHaveBeenCalledOnce();
});
it('queues the second download until the first is dropped', async () => {
  const requests: string[] = [];
  const decoder = new Decoder(new FakeAudioContext().create(), async (input, init) => {
    requests.push(String(input));
    if (input === 'a')
      await new Promise((_, reject) => init!.signal!.addEventListener('abort', () => reject()));
    return new Response('valid', {
      headers: { 'X-Melodico-Stream': 'original', 'X-Melodico-Duration': '90.000' }
    });
  });
  const a = decoder.load(first, 'a'),
    b = decoder.load(second, 'b');
  await settle();
  expect(requests).toEqual(['a']);
  decoder.keep(['b']);
  expect(await a).toBeNull();
  expect(await b).not.toBeNull();
  expect(decoder.get('b')).toMatchObject({ stream: 'original', duration: 90 });
  expect(requests).toEqual(['a', 'b']);
});

it('reads the encoded rate before decodeAudioData detaches the bytes', async () => {
  const context = new FakeAudioContext();
  const decoder = new Decoder(
    context.create(),
    async () =>
      new Response(new Uint8Array([0xff, 0xfb, 0x94, 0]), {
        headers: { 'X-Melodico-Stream': 'mp3_320', 'X-Melodico-Duration': '90.000' }
      })
  );
  await decoder.load(first, 'mp3');
  expect(decoder.get('mp3')?.trim).toEqual({ start: 1105 / 48000, length: 90 });
});
