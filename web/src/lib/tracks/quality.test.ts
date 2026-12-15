import { describe, expect, it } from 'vitest';
import { qualityOf } from './quality';

const flac = { codec: 'flac', bit_depth: 24, sample_rate: 96000, bitrate: 2950, lossless: true };

describe('the quality column', () => {
  it('shows bits and kHz of a lossless file, with bit rate and size', () => {
    expect(qualityOf({ ...flac, hires: true }, 47_290_000, 'it')).toEqual({
      codec: 'FLAC',
      depth: '24/96',
      detail: '2.950 kbps · 45,1 MB'
    });
    const cd = { ...flac, bit_depth: 16, sample_rate: 44100, bitrate: 900, hires: false };
    expect(qualityOf(cd, 1024, 'en').depth).toBe('16/44.1');
    expect(qualityOf(cd, 1024, 'it').depth).toBe('16/44,1');
  });

  it('shows the codec alone for a lossy file, and the size without a bit rate', () => {
    const mp3 = { codec: 'mp3', bitrate: 320, lossless: false, hires: false, sample_rate: 44100 };
    expect(qualityOf(mp3, 10 * 1024 * 1024, 'en')).toEqual({
      codec: 'MP3',
      depth: null,
      detail: '320 kbps · 10 MB'
    });
    expect(qualityOf({ ...mp3, bitrate: null }, 2048, 'en').detail).toBe('2 kB');
  });
});
