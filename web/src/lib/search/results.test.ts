import { describe, expect, it } from 'vitest';
import { groups, move } from './results';

const none = { albums: [], artists: [], tracks: [], playlists: [] };

describe('groups', () => {
  it('lists the kinds in the order of the palette and leaves out the empty ones', () => {
    const found = {
      ...none,
      playlists: [{ id: 4, name: 'Notturni', cover_hash: null }],
      tracks: [
        {
          id: 7,
          title: 'Marea',
          artist: 'Aurora Fields',
          album: 'Neon Tide',
          album_id: 1,
          duration_ms: 1,
          cover_hash: null
        }
      ],
      albums: [
        {
          id: 1,
          title: 'Neon Tide',
          artist: 'Aurora Fields',
          artist_id: 3,
          year: 2021,
          cover_hash: null
        }
      ]
    };
    expect(groups(found).map((g) => g.kind)).toEqual(['album', 'track', 'playlist']);
    expect(groups(none)).toEqual([]);
  });

  it('opens the album of a track, with its cover', () => {
    const marea = {
      id: 7,
      title: 'Marea',
      artist: null,
      album: 'Neon Tide',
      album_id: 1,
      duration_ms: 1,
      cover_hash: 'ab12'
    };
    const [group] = groups({ ...none, tracks: [marea] });
    expect(group.items[0]).toMatchObject({
      id: 7,
      target: 1,
      detail: [null, 'Neon Tide'],
      cover: '/api/images/album/1?size=64&v=ab12'
    });
  });

  it('asks no cover of an album or a playlist without one', () => {
    const [albums, playlists] = groups({
      ...none,
      albums: [
        { id: 1, title: 'Neon Tide', artist: null, artist_id: null, year: null, cover_hash: null }
      ],
      playlists: [{ id: 4, name: 'Notturni', cover_hash: null }]
    });
    expect(albums.items[0].cover).toBeUndefined();
    expect(playlists.items[0].cover).toBeUndefined();
  });

  it('gives an artist its count of albums, and its picture when it has one', () => {
    const [group] = groups({
      ...none,
      artists: [
        { id: 3, name: 'Beyoncé', album_count: 2, image: null },
        { id: 4, name: 'Adele', album_count: 1, image: '42' }
      ]
    });
    expect(group.items[0]).toMatchObject({ kind: 'artist', target: 3, albums: 2 });
    expect(group.items[0].cover).toBeUndefined();
    expect(group.items[1].cover).toBe('/api/images/artist/4?size=64&v=42');
  });
});

describe('move', () => {
  it('wraps around at both ends', () => {
    expect(move(0, 1, 3)).toBe(1);
    expect(move(2, 1, 3)).toBe(0);
    expect(move(0, -1, 3)).toBe(2);
    expect(move(0, 1, 0)).toBe(0);
  });
});
