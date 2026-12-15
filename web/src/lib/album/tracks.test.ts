import { describe, expect, it } from 'vitest';
import type { components } from '../api/schema';
import { albumLayout, nextSort, qualityOf, sortTracks, toggleColumn } from './tracks';

type Track = components['schemas']['Track'];
const track = (id: number, title: string, last_played_at: number | null = null) =>
  ({ id, title, last_played_at }) as Track;
const ids = (tracks: Track[]) => tracks.map((t) => t.id);

describe('tracks of an album', () => {
  const tracks = [
    track(1, 'Sponda', 300),
    track(2, 'guado', 100),
    track(3, 'Riva'),
    track(4, 'Foce', 200)
  ];

  it('keeps the album order, or sorts by title and by last play', () => {
    expect(ids(sortTracks(tracks, 'album', 'it'))).toEqual([1, 2, 3, 4]);
    expect(ids(sortTracks(tracks, 'title-asc', 'it'))).toEqual([4, 2, 3, 1]);
    expect(ids(sortTracks(tracks, 'title-desc', 'it'))).toEqual([1, 3, 2, 4]);
    // Never played is the furthest.
    expect(ids(sortTracks(tracks, 'last-recent', 'it'))).toEqual([1, 4, 2, 3]);
    expect(ids(sortTracks(tracks, 'last-oldest', 'it'))).toEqual([3, 2, 4, 1]);
  });

  it('a tie keeps the album order', () => {
    const same = [track(1, 'B'), track(2, 'A'), track(3, 'b')];
    expect(ids(sortTracks(same, 'title-asc', 'it'))).toEqual([2, 1, 3]);
  });

  it('a click on a header gives its first direction, then the other', () => {
    expect(nextSort('album', 'title')).toBe('title-asc');
    expect(nextSort('title-asc', 'title')).toBe('title-desc');
    expect(nextSort('title-desc', 'title')).toBe('title-asc');
    expect(nextSort('title-asc', 'last')).toBe('last-recent');
    expect(nextSort('last-recent', 'last')).toBe('last-oldest');
  });

  it('shows or hides a column of every track list, each once', () => {
    expect(toggleColumn(['album', 'plays'], 'last_played', true)).toEqual([
      'album',
      'plays',
      'last_played'
    ]);
    expect(toggleColumn(['album', 'plays'], 'plays', true)).toEqual(['album', 'plays']);
    expect(toggleColumn(['album', 'plays'], 'plays', false)).toEqual(['album']);
    expect(toggleColumn(['album'], 'quality', false)).toEqual(['album']);
  });

  it('describes the quality of a lossless and of a lossy file', () => {
    const flac = {
      codec: 'flac',
      lossless: true,
      hires: false,
      bit_depth: 16,
      sample_rate: 44_100,
      bitrate: 912
    };
    expect(qualityOf(flac, 3 * 1024 * 1024, 'it')).toEqual({
      codec: 'FLAC',
      depth: '16/44,1',
      detail: '912 kbps · 3 MB',
      title: 'FLAC · 16 bit · 44,1 kHz · 912 kbps'
    });
    const mp3 = { codec: 'mp3', lossless: false, hires: false, sample_rate: 48_000, bitrate: 1320 };
    expect(qualityOf(mp3, 1024, 'en')).toEqual({
      codec: 'MP3',
      depth: '',
      detail: '1,320 kbps · 1 kB',
      title: 'MP3 · 48 kHz · 1,320 kbps'
    });
  });
});

describe('albumLayout', () => {
  const all = ['rating', 'plays', 'last_played', 'duration', 'quality'] as const;

  it('shows every column on a desktop, and before the table has a width', () => {
    expect(albumLayout([...all], 1128)).toEqual({ columns: [...all], stacked: false });
    expect(albumLayout([...all], 0)).toEqual({ columns: [...all], stacked: false });
  });

  it('hides the columns that do not fit, the duration last but the rating', () => {
    expect(albumLayout([...all], 650)).toEqual({
      columns: ['rating', 'duration'],
      stacked: false
    });
    expect(albumLayout([...all], 500)).toEqual({ columns: ['duration'], stacked: true });
  });

  it('puts the rating under the title on a phone', () => {
    expect(albumLayout([...all], 358)).toEqual({ columns: [], stacked: true });
    expect(albumLayout(['plays', 'duration'], 358)).toEqual({ columns: [], stacked: false });
  });
});
