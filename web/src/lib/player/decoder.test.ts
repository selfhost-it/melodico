import { expect, vi, it } from 'vitest';
import { Decoder } from './decoder';
import { first, second, settle } from './engine-fixture';
import { FakeAudioContext, fakeBuffer } from './fake-context';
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

it.each([null, '1'])('checks actual bytes with Content-Length %s', async (length) => {
  const ctx = new FakeAudioContext();
  const decode = vi.spyOn(ctx, 'decodeAudioData');
  let signal: AbortSignal | undefined;
  const decoder = new Decoder(ctx.create(), async (_, init) => {
    signal = init?.signal ?? undefined;
    const headers = new Headers();
    if (length !== null) headers.set('Content-Length', length);
    // Reuse a single block to reach the guard without a fixture of 256 MiB.
    const chunk = new Uint8Array(1024 * 1024);
    let remaining = 257;
    return new Response(
      new ReadableStream({
        pull(controller) {
          controller.enqueue(chunk);
          if (!--remaining) controller.close();
        }
      }),
      { headers }
    );
  });
  expect(await decoder.load(first, 'stream')).toBeNull();
  expect(signal?.aborted).toBe(true);
  expect(decode).not.toHaveBeenCalled();
});

it('cancels the active and queued requests across rapid skips', async () => {
  const requests: string[] = [];
  let active = 0;
  let peak = 0;
  const decoder = new Decoder(new FakeAudioContext().create(), async (input, init) => {
    requests.push(String(input));
    peak = Math.max(peak, ++active);
    try {
      if (input === 'a') {
        await new Promise((_, reject) => init!.signal!.addEventListener('abort', () => reject()));
      }
      return new Response('audio');
    } finally {
      active--;
    }
  });
  const a = decoder.load(first, 'a');
  const b = decoder.load(second, 'b');
  await settle();
  decoder.keep(['b']);
  const c = decoder.load({ ...first, id: 9 }, 'c');
  decoder.keep(['c']);
  expect(await a).toBeNull();
  expect(await b).toBeNull();
  expect(await c).not.toBeNull();
  expect(peak).toBe(1);
  expect(requests).toEqual(['a', 'c']);
  expect(decoder.get('a')).toBeUndefined();
  expect(decoder.get('b')).toBeUndefined();
});

it('cancels a stalled reader and admits the next request without another chunk', async () => {
  const cancel = vi.fn();
  const firstBody = new ReadableStream({ cancel });
  const decoder = new Decoder(
    new FakeAudioContext().create(),
    async (url) => new Response(url === 'a' ? firstBody : 'audio')
  );
  const stale = decoder.load(first, 'a');
  const current = decoder.load(second, 'b');
  await settle();
  expect(firstBody.locked).toBe(true);
  decoder.keep(['b']);
  expect(cancel).toHaveBeenCalledOnce();
  expect(await stale).toBeNull();
  expect(await current).not.toBeNull();
});

it('does not start decoding after a skip during the input copy', async () => {
  const context = new FakeAudioContext();
  const decode = vi.spyOn(context, 'decodeAudioData');
  const copy = Promise.withResolvers<ArrayBuffer>();
  const blob = vi.spyOn(Blob.prototype, 'arrayBuffer').mockReturnValueOnce(copy.promise);
  try {
    const decoder = new Decoder(context.create(), async () => new Response('audio'));
    const stale = decoder.load(first, 'a');
    await settle();
    expect(blob).toHaveBeenCalledOnce();
    decoder.keep([]);
    copy.resolve(new ArrayBuffer(16));
    expect(await stale).toBeNull();
    expect(decode).not.toHaveBeenCalled();
  } finally {
    blob.mockRestore();
    decode.mockRestore();
  }
});

it('discards a stale native decode before downloading the new selection', async () => {
  const context = new FakeAudioContext();
  const native = Promise.withResolvers<AudioBuffer>();
  const decode = vi.spyOn(context, 'decodeAudioData').mockReturnValueOnce(native.promise);
  const fetch = vi.fn(async () => new Response('audio'));
  const decoder = new Decoder(context.create(), fetch);
  const stale = decoder.load(first, 'a');
  await settle();
  expect(decode).toHaveBeenCalledOnce();
  decoder.keep([]);
  const current = decoder.load(second, 'b');
  await settle();
  expect(fetch).toHaveBeenCalledOnce();
  native.resolve(fakeBuffer());
  expect(await stale).toBeNull();
  expect(await current).not.toBeNull();
  expect(decoder.get('a')).toBeUndefined();
  expect(fetch).toHaveBeenCalledTimes(2);
});
