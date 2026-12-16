import { describe, expect, it, vi } from 'vitest';
import type { components } from '../api/schema';
import type { MenuItem, Submenu } from '../components/menu';
import { headerOf, menuOf, type Can, type Run, type Target } from './menus';

type Track = components['schemas']['Track'];

const track = {
  id: 7,
  title: 'Blu',
  album_id: 3,
  artists: [{ id: 5, name: 'Pittori' }],
  duration_ms: 222_000,
  disabled: false,
  cover_hash: 'ab12'
} as Track;

const run = (): Run => ({
  playNext: vi.fn(),
  add: vi.fn(),
  goToAlbum: vi.fn(),
  goToArtist: vi.fn(),
  download: vi.fn(),
  setDisabled: vi.fn(),
  playlists: vi.fn(() => ({ component: () => ({}), props: {} }) as unknown as Submenu),
  searchMetadata: vi.fn()
});

const user: Can = { contribute: true, download: true, metadata: false };
const listener: Can = { contribute: false, download: false, metadata: false };

/** The labels, with "—" for a separator. */
const labels = (items: MenuItem[]) => items.map((i) => ('separator' in i ? '—' : i.label));
const pick = (items: MenuItem[], label: string) => {
  const item = items.find((i) => !('separator' in i) && i.label === label);
  if (!item || 'separator' in item || 'submenu' in item) throw new Error(`no ${label}`);
  return item;
};

describe('menuOf', () => {
  it('gives a track the entries of the Tracks page', () => {
    expect(labels(menuOf({ kind: 'track', track }, user, run()))).toEqual([
      'Riproduci dopo',
      'Aggiungi alla coda',
      'Aggiungi a playlist',
      '—',
      'Vai all’album',
      'Vai all’artista',
      'Scarica',
      '—',
      'Disattiva il brano'
    ]);
  });

  it('hides "Disattiva" and the download from a listener', () => {
    expect(labels(menuOf({ kind: 'track', track }, listener, run()))).toEqual([
      'Riproduci dopo',
      'Aggiungi alla coda',
      '—',
      'Vai all’album',
      'Vai all’artista'
    ]);
  });

  it('shows the download to a listener with the permission', () => {
    const items = menuOf(
      { kind: 'track', track },
      { contribute: false, download: true, metadata: false },
      run()
    );
    expect(labels(items)).toContain('Scarica');
    expect(labels(items)).not.toContain('Disattiva il brano');
  });

  it('turns a disabled track back on and keeps it out of the queue', () => {
    const r = run();
    const items = menuOf({ kind: 'track', track: { ...track, disabled: true } }, user, r);
    expect(pick(items, 'Riproduci dopo').disabled).toBe(true);
    expect(pick(items, 'Aggiungi alla coda').disabled).toBe(true);
    const on = pick(items, 'Riattiva il brano');
    expect(on.hint).toBe('Torna nella riproduzione');
    on.onSelect();
    expect(r.setDisabled).toHaveBeenCalledWith(expect.objectContaining({ id: 7 }), false);
  });

  it('runs each entry on its target', () => {
    const r = run();
    const target: Target = { kind: 'track', track };
    const items = menuOf(target, user, r);
    for (const label of labels(items)) {
      if (label !== '—' && label !== 'Aggiungi a playlist') pick(items, label).onSelect();
    }
    expect(r.playNext).toHaveBeenCalledWith(target);
    expect(r.add).toHaveBeenCalledWith(target);
    expect(r.goToAlbum).toHaveBeenCalledWith(3);
    expect(r.goToArtist).toHaveBeenCalledWith(5);
    expect(r.download).toHaveBeenCalledWith('track', 7);
    expect(r.setDisabled).toHaveBeenCalledWith(track, true);
  });

  it('gives an album its artist and its ZIP, an artist the queue only', () => {
    const r = run();
    const album = menuOf({ kind: 'album', id: 3, title: 'Blu', artist_id: 5 }, user, r);
    expect(labels(album)).toEqual([
      'Riproduci dopo',
      'Aggiungi alla coda',
      'Aggiungi a playlist',
      '—',
      'Vai all’artista',
      'Scarica'
    ]);
    pick(album, 'Scarica').onSelect();
    expect(r.download).toHaveBeenCalledWith('album', 3);
    const artist = menuOf({ kind: 'artist', id: 5, name: 'Pittori' }, user, r);
    expect(labels(artist)).toEqual(['Riproduci dopo', 'Aggiungi alla coda']);
  });

  it('gives an album "Cerca metadati" when the user may search Deezer, never a track', () => {
    const r = run();
    const editor: Can = { ...user, metadata: true };
    const album = menuOf({ kind: 'album', id: 3, title: 'Blu', artist_id: 5 }, editor, r);
    expect(labels(album)).toEqual([
      'Riproduci dopo',
      'Aggiungi alla coda',
      'Aggiungi a playlist',
      '—',
      'Vai all’artista',
      'Scarica',
      'Cerca metadati'
    ]);
    pick(album, 'Cerca metadati').onSelect();
    expect(r.searchMetadata).toHaveBeenCalledWith(3);
    expect(labels(menuOf({ kind: 'track', track }, editor, r))).not.toContain('Cerca metadati');
    expect(labels(menuOf({ kind: 'artist', id: 5, name: 'Pittori' }, editor, r))).toEqual([
      'Riproduci dopo',
      'Aggiungi alla coda'
    ]);
  });
});

describe('"Aggiungi a playlist"', () => {
  it('opens the playlists of the user for a track or an album, never for a listener', () => {
    const r = run();
    const items = menuOf({ kind: 'track', track }, user, r);
    const entry = items.find((i) => 'submenu' in i);
    expect(entry && 'submenu' in entry && entry.hint).toBe('Scegli una playlist');
    // An album goes in whole: the hint says so.
    const album = menuOf({ kind: 'album', id: 3, title: 'Blu' }, user, r).find(
      (i) => 'submenu' in i
    );
    expect(album && 'submenu' in album && album.hint).toBe('Aggiunge tutti i brani');
    expect(r.playlists).toHaveBeenCalledWith({ kind: 'track', track });
    expect(labels(menuOf({ kind: 'track', track }, listener, run()))).not.toContain(
      'Aggiungi a playlist'
    );
    const artist = menuOf({ kind: 'artist', id: 5, name: 'Pittori' }, user, run());
    expect(labels(artist)).not.toContain('Aggiungi a playlist');
  });
});

describe('headerOf', () => {
  it('names a track with its artists and length, as on the Tracks page', () => {
    expect(headerOf({ kind: 'track', track })).toEqual({
      title: 'Blu',
      subtitle: 'Pittori · 3:42',
      cover: '/api/images/album/3?size=64&v=ab12'
    });
    // An album without a cover: the placeholder, no request that would be a 404.
    expect(headerOf({ kind: 'track', track: { ...track, cover_hash: null } }).cover).toBeNull();
  });

  it('names an album with its cover and an artist with the name alone', () => {
    expect(headerOf({ kind: 'album', id: 3, title: 'Blu' })).toEqual({
      title: 'Blu',
      cover: '/api/images/album/3?size=64'
    });
    expect(headerOf({ kind: 'artist', id: 5, name: 'Pittori' })).toEqual({ title: 'Pittori' });
  });

  it('asks for the cover of its hash, and for none when the album has no cover', () => {
    expect(headerOf({ kind: 'album', id: 3, title: 'Blu', cover_hash: 'ab12' }).cover).toBe(
      '/api/images/album/3?size=64&v=ab12'
    );
    expect(headerOf({ kind: 'album', id: 3, title: 'Blu', cover_hash: null }).cover).toBeNull();
  });
});
