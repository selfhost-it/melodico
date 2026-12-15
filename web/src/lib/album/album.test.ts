import { describe, expect, it } from 'vitest';
import { coverUrl, formatAverage, formatOf, shuffleStart, type Album } from './album';

const track = (id: number, disabled = false) => ({
  id,
  duration_ms: 1000,
  title: `T${id}`,
  disabled
});

describe('album page', () => {
  it('asks for the cover by its hash, and for none without one', () => {
    const album = { id: 7, cover_hash: 'abc' } as Album;
    expect(coverUrl(album, 512)).toBe('/api/images/album/7?size=512&v=abc');
    expect(coverUrl({ ...album, cover_hash: null }, 512)).toBeUndefined();
  });

  it('shows the format of the album in the language', () => {
    expect(formatOf('FLAC 16/44.1', 'it')).toBe('FLAC 16/44,1');
    expect(formatOf('FLAC 16/44.1', 'en')).toBe('FLAC 16/44.1');
    expect(formatOf('MP3 320', 'it')).toBe('MP3 320');
    expect(formatOf('mixed', 'it')).toBe('Misto');
    expect(formatOf('mixed', 'en')).toBe('Mixed');
  });

  it('shows the average of the tracks with one decimal, in the language', () => {
    expect(formatAverage(4.25, 'it')).toBe('4,3');
    expect(formatAverage(4, 'en')).toBe('4.0');
    expect(formatAverage(null, 'it')).toBe('–');
  });

  it('shuffles from a playable track', () => {
    const tracks = [track(1, true), track(2), track(3, true), track(4)];
    expect(shuffleStart(tracks, () => 0)).toBe(1);
    expect(shuffleStart(tracks, () => 0.99)).toBe(3);
    expect(shuffleStart([track(1, true)], () => 0.5)).toBe(0);
  });
});
