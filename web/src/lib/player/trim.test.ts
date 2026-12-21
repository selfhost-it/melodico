import { it, expect } from 'vitest';
import { mp3Info, trimOf } from './trim';

function header(xing = 'Xing', id3 = false, encoder = 'LAME3.100') {
  const bytes = new Uint8Array(512);
  let i = 0;
  if (id3) {
    bytes.set([73, 68, 51, 4, 0, 0, 0, 0, 1, 1]);
    i = 139;
  }
  bytes.set([0xff, 0xfb, 0x90, 0], i);
  i += 36;
  bytes.set(new TextEncoder().encode(xing), i);
  bytes.set([0, 0, 0, 15, 0, 0, 0, 100], i + 4);
  i += 120;
  bytes.set(new TextEncoder().encode(encoder), i);
  bytes.set([0x24, 0x03, 0x60], i + 21);
  return bytes;
}
it.each(['Xing', 'Info'])('reads %s with and without a leading ID3v2 tag', (tag) => {
  for (const id3 of [true, false]) {
    const info = mp3Info(header(tag, id3));
    expect(info).toEqual({ rate: 44100, samples: 115200, delay: 576, padding: 864 });
    const length = (115200 - 576 - 864) / 44100;
    expect(trimOf(info, {}, 115200 / 44100)).toEqual({ start: 1105 / 44100, length });
    expect(trimOf(info, {}, length)).toBeUndefined();
  }
});
it.each(['LAME3.100', 'Lavf61.7', 'Lavc61.19'])('trims the LAME layout from %s', (encoder) => {
  const info = mp3Info(header('Xing', true, encoder));
  expect(trimOf(info, {}, 115200 / 44100)).toEqual({
    start: 1105 / 44100,
    length: (115200 - 576 - 864) / 44100
  });
});
it('leaves other formats, truncated data and untagged originals intact', () => {
  expect(mp3Info(header('Xing', false, 'unknown'))).toEqual({ rate: 44100 });
  expect(mp3Info(new Uint8Array(32))).toBeUndefined();
  expect(mp3Info(header().slice(0, 3))).toBeUndefined();
  expect(trimOf(mp3Info(header('none')), {}, 2)).toBeUndefined();
  expect(trimOf(mp3Info(header().slice(0, 176)), {}, 115200 / 44100)).toBeUndefined();
});
it.each(['mp3_128', 'mp3_320'])('uses encoded rate and original duration on %s', (stream) => {
  const bytes = header('none');
  bytes.set([0xff, 0xf3, 0x94, 0]);
  expect(trimOf(mp3Info(bytes), { stream, duration: 5 }, 5.1)).toEqual({
    start: 1105 / 24000,
    length: 5
  });
});
