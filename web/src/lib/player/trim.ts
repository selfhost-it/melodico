type Mp3 = { rate: number; samples?: number; delay?: number; padding?: number };
export type Trim = { start: number; length: number };

/** Only inspect the first Layer III frame. Pipe encodes have a rate but no Xing header. */
export function mp3Info(bytes: Uint8Array): Mp3 | undefined {
  const tag = (i: number, n = 4) => String.fromCharCode(...bytes.subarray(i, i + n));
  let i = 0;
  if (tag(0, 3) === 'ID3') {
    if (bytes.length < 10) return;
    for (const b of bytes.subarray(6, 10)) {
      if (b > 127) return;
      i = i * 128 + b;
    }
    i += 10;
    if (bytes[3] === 4 && bytes[5] & 16) i += 10;
  }
  if (i + 4 > bytes.length || bytes[i] !== 255 || (bytes[i + 1] & 0xe6) !== 0xe2) return;
  const version = (bytes[i + 1] >> 3) & 3;
  const base = [44100, 48000, 32000][(bytes[i + 2] >> 2) & 3];
  if (version === 1 || !base || bytes[i + 2] >= 240) return;
  const mpeg1 = version === 3;
  const rate = base / (mpeg1 ? 1 : version === 2 ? 2 : 4);
  const mono = bytes[i + 3] >> 6 === 3;
  const side = mpeg1 ? (mono ? 17 : 32) : mono ? 9 : 17;
  const crc = !(bytes[i + 1] & 1);
  i += 4 + side;
  const xing = () => tag(i) === 'Xing' || tag(i) === 'Info';
  if (crc && !xing()) i += 2;
  if (!xing() || i + 12 > bytes.length) return { rate };
  const data = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const flags = data.getUint32(i + 4);
  if (!(flags & 1)) return { rate };
  const samples = data.getUint32(i + 8) * (mpeg1 ? 1152 : 576);
  i += 12 + (flags & 2 ? 4 : 0) + (flags & 4 ? 100 : 0) + (flags & 8 ? 4 : 0);
  if (!['LAME', 'Lavf', 'Lavc'].includes(tag(i)) || i + 24 > bytes.length) return { rate };
  const delay = (bytes[i + 21] << 4) | (bytes[i + 22] >> 4);
  const padding = ((bytes[i + 22] & 15) << 8) | bytes[i + 23];
  return { rate, samples, delay, padding };
}

export function trimOf(
  info: Mp3 | undefined,
  stream: { stream?: string | null; duration?: number },
  decoded: number
): Trim | undefined {
  if (!info) return;
  const { rate, samples, delay, padding } = info;
  if (stream.stream === 'mp3_320' || stream.stream === 'mp3_128') {
    const length = stream.duration;
    const start = 1105 / rate;
    if (length && length > 0 && length + start <= decoded + 0.001) return { start, length };
    return;
  }
  if (samples === undefined || delay === undefined || padding === undefined) return;
  // Some decoders already remove both ends. Only trim a complete set of MPEG frames.
  if (Math.abs(decoded - samples / rate) > 0.001 || padding < 529 || samples <= delay + padding)
    return;
  return { start: (delay + 529) / rate, length: (samples - delay - padding) / rate };
}
