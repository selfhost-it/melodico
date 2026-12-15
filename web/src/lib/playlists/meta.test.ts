import { describe, expect, it } from 'vitest';
import { freeName, playlistFilters, playlistMeta, suggestName, type PlaylistFilter } from './meta';

// The messages of the tests are in Italian, the base language.
describe('playlistMeta', () => {
  const now = new Date(2026, 11, 9, 12);
  const yesterday = new Date(2026, 11, 8, 6).getTime() / 1000;

  it('counts the tracks and tells when the playlist changed', () => {
    const meta = playlistMeta({ kind: 'manual', track_count: 32, updated_at: yesterday }, now);
    expect(meta).toBe('32 brani · aggiornata ieri');
    const one = playlistMeta({ kind: 'manual', track_count: 1, updated_at: yesterday }, now);
    expect(one).toBe('1 brano · aggiornata ieri');
  });

  it('says that a smart playlist updates itself', () => {
    const meta = playlistMeta({ kind: 'smart', track_count: 12, updated_at: 0 }, now);
    expect(meta).toBe('12 brani · Si aggiorna da sola');
  });
});

describe('freeName', () => {
  it('numbers the name while another playlist has it', () => {
    expect(freeName('Nuova playlist', [])).toBe('Nuova playlist');
    expect(freeName('Nuova playlist', ['Nuova playlist'])).toBe('Nuova playlist 2');
    expect(freeName('Nuova playlist', ['Nuova playlist', 'Nuova playlist 2'])).toBe(
      'Nuova playlist 3'
    );
  });
});

describe('suggestName', () => {
  const track = (artist: string, genre: string) => ({
    artists: [{ name: artist }],
    genres: [{ name: genre }]
  });
  const now = new Date(2026, 11, 9);

  it('names the only artist, else the only genre, else the day', () => {
    const pittori = [track('Pittori', 'Jazz'), track('Pittori', 'Rock')];
    expect(suggestName(pittori, now, 'it')).toBe('Il meglio di Pittori');
    const jazz = [track('Pittori', 'Jazz'), track('Marta Vinci', 'Jazz')];
    expect(suggestName(jazz, now, 'it')).toBe('Jazz · selezione');
    const mixed = [track('Pittori', 'Jazz'), track('Marta Vinci', 'Rock')];
    expect(suggestName(mixed, now, 'it')).toBe('Selezione del 9 dicembre');
  });
});

describe('playlistFilters', () => {
  it('sorts the playlists as the Playlists page does', () => {
    const list = [
      { mine: true, kind: 'manual' },
      { mine: true, kind: 'smart' },
      { mine: false, kind: 'manual' }
    ];
    const count = (filter: PlaylistFilter) => list.filter(playlistFilters[filter]).length;
    expect(['all', 'mine', 'smart', 'shared'].map((f) => count(f as PlaylistFilter))).toEqual([
      3, 1, 1, 1
    ]);
  });
});
