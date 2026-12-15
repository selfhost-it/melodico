import { describe, expect, it } from 'vitest';
import type { components } from '../api/schema';
import { collaboration, trackCover } from './collab';

type Track = components['schemas']['Track'];

const track = (fields: Partial<Track>) =>
  ({ album: 'Ospiti', album_id: 4, year: 2022, artists: [], guests: [], ...fields }) as Track;
const lena = { id: 1, name: 'Lena Varo' };
const miro = { id: 2, name: 'Miro Sol' };
const ada = { id: 3, name: 'Ada Neri' };

describe('collaboration', () => {
  it('names a guest with the main artists and the album', () => {
    expect(collaboration(track({ artists: [lena], guests: [miro] }), 2)).toEqual({
      kind: 'Ospite',
      line: 'Lena Varo · Ospiti'
    });
  });

  it('gives a main artist the album, its year and the other artists', () => {
    const insieme = track({ album: 'Inverno', year: 2023, artists: [lena, miro], guests: [ada] });
    expect(collaboration(insieme, 1)).toEqual({
      kind: 'Con Miro Sol, Ada Neri',
      line: 'Inverno · 2023'
    });
    expect(collaboration(track({ album: 'Download', year: null, artists: [lena] }), 1)).toEqual({
      kind: undefined,
      line: 'Download'
    });
  });
});

describe('trackCover', () => {
  it('asks only for a cover the album has', () => {
    expect(trackCover(track({ album_id: 4, cover_hash: 'abc' }))).toBe(
      '/api/images/album/4?size=128&v=abc'
    );
    expect(trackCover(track({ album_id: 5, cover_hash: null }))).toBeUndefined();
  });
});
