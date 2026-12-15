import { describe, expect, it } from 'vitest';
import { artistsOf, coverOf, formatQuality } from './now';

const lossless = { codec: 'flac', lossless: true, hires: true };

describe('formatQuality', () => {
  it('writes depth and rate of a lossless track, as the server writes an album', () => {
    expect(formatQuality({ ...lossless, bit_depth: 24, sample_rate: 96_000 })).toBe('FLAC 24/96');
    expect(formatQuality({ ...lossless, bit_depth: 16, sample_rate: 44_100 })).toBe('FLAC 16/44.1');
    expect(formatQuality({ ...lossless, codec: 'alac' })).toBe('ALAC');
  });

  it('writes the bitrate of a lossy track', () => {
    expect(formatQuality({ codec: 'mp3', lossless: false, hires: false, bitrate: 320 })).toBe(
      'MP3 320'
    );
    expect(formatQuality({ codec: 'wma', lossless: false, hires: false })).toBe('WMA');
    expect(formatQuality(undefined)).toBe('');
  });
});

describe('what the island shows of a track', () => {
  const track = { id: 1, duration_ms: 1000, title: 'Undertow' };

  it('joins the artists and finds the cover of the album', () => {
    const artists = [
      { id: 1, name: 'Halcyon Drive' },
      { id: 2, name: 'Mira Sol' }
    ];
    expect(artistsOf({ ...track, artists })).toBe('Halcyon Drive, Mira Sol');
    expect(artistsOf(track)).toBe('');
    expect(coverOf({ ...track, album_id: 7, cover_hash: 'ab12' }, 256)).toBe(
      '/api/images/album/7?size=256&v=ab12'
    );
    expect(coverOf({ ...track, album_id: 7 }, 256)).toBeUndefined();
  });
});
