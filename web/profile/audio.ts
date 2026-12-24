import { Decoder } from '../src/lib/player/decoder';

const rate = 48_000;
const seconds = 300;
const dataBytes = rate * seconds * 2 * 2;
const length = dataBytes + 44;
const traffic = { requests: 0, bytes: 0 };

// Stereo S16LE with nonzero sample bytes. Allocate one chunk per pull, keeping no fixture-sized buffer.
function header(bytes: Uint8Array) {
  const view = new DataView(bytes.buffer);
  const text = (offset: number, tag: string) => bytes.set(new TextEncoder().encode(tag), offset);
  text(0, 'RIFF');
  view.setUint32(4, length - 8, true);
  text(8, 'WAVEfmt ');
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true);
  view.setUint16(22, 2, true);
  view.setUint32(24, rate, true);
  view.setUint32(28, rate * 4, true);
  view.setUint16(32, 4, true);
  view.setUint16(34, 16, true);
  text(36, 'data');
  view.setUint32(40, dataBytes, true);
}

function wav() {
  traffic.requests++;
  let sent = 44;
  const body = new ReadableStream({
    start(controller) {
      const bytes = new Uint8Array(44);
      header(bytes);
      controller.enqueue(bytes);
      traffic.bytes += bytes.byteLength;
    },
    pull(controller) {
      const chunk = new Uint8Array(Math.min(64 * 1024, length - sent)).fill(1);
      controller.enqueue(chunk);
      sent += chunk.byteLength;
      traffic.bytes += chunk.byteLength;
      if (sent === length) controller.close();
    }
  });
  return Promise.resolve(new Response(body, { headers: { 'Content-Length': String(length) } }));
}

// The decoder only needs decodeAudioData. An offline context fixes the sample rate.
const context = new OfflineAudioContext(2, 1, rate);
const decoder = new Decoder(context as unknown as AudioContext, wav);
const pair = ['first', 'second'];

// Count a URL once even if two voices will share it. The synthetic input has
// two channels. For a real track the channel count is unknown before decode.
function projected(urls: string[]) {
  let total = 0;
  for (const url of new Set(urls)) {
    const entry = decoder.get(url);
    if (!entry || entry.buffer === null) continue;
    const samples = entry.buffer
      ? entry.buffer.length * entry.buffer.numberOfChannels
      : seconds * context.sampleRate * 2;
    total += samples * Float32Array.BYTES_PER_ELEMENT;
  }
  return total;
}

export async function step(action: 'first' | 'second' | 'keep' | 'clear') {
  let planned: number | undefined;
  if (action === 'keep') decoder.keep(['second']);
  else if (action === 'clear') decoder.keep([]);
  else {
    const id = action === 'first' ? 1 : 2;
    const loading = decoder.load({ id, duration_ms: seconds * 1000 }, action);
    planned = projected(action === 'first' ? ['first', 'first'] : pair);
    const buffer = await loading;
    if (
      buffer?.length !== seconds * rate ||
      buffer.numberOfChannels !== 2 ||
      buffer.sampleRate !== rate
    )
      throw new Error('Unexpected PCM format');
  }
  const pcm = projected(pair);
  return { ...traffic, planned: planned ?? pcm, pcm };
}
