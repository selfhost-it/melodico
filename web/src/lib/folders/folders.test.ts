import { describe, expect, it } from 'vitest';
import {
  crumbsOf,
  hasAudio,
  namesOf,
  folderHref,
  tagFields,
  totals,
  typeOf,
  type Entry
} from './folders';

const entry = (name: string, kind: Entry['kind'], more: Partial<Entry> = {}): Entry => ({
  name,
  kind,
  size: 0,
  tracks: 0,
  duration_ms: 0,
  untagged: false,
  ...more
});

const tags = {
  title: null,
  artists: [],
  album_artists: [],
  album: null,
  track: null,
  track_total: null,
  disc: null,
  disc_total: null,
  year: null,
  date: null,
  genres: [],
  compilation: false
};

describe('the Folders page', () => {
  it('splits a path and encodes each name for the address', () => {
    expect(namesOf('')).toEqual([]);
    expect(namesOf('Pittori/2020 – Blu')).toEqual(['Pittori', '2020 – Blu']);
    expect(folderHref('music', ['Rock & Roll', '50% #1?'])).toBe(
      '/settings/library/music/Rock%20%26%20Roll/50%25%20%231%3F'
    );
    expect(folderHref('audiobooks')).toBe('/settings/library/audiobooks');
    expect(folderHref(null)).toBe('/settings/library');
  });

  it('sums the tracks of the library below a folder, not the other files', () => {
    const entries = [
      entry('A', 'folder', { size: 1000, tracks: 3, duration_ms: 600_000 }),
      entry('Empty', 'folder'),
      entry('x.flac', 'audio', { size: 50, tracks: 1, duration_ms: 1_499 }),
      entry('y.flac', 'audio', { size: 70 }),
      entry('cover.jpg', 'other', { size: 9 })
    ];
    expect(totals(entries)).toEqual({ folders: 2, tracks: 4, size: 1050, seconds: 601 });
  });

  it('starts the breadcrumb above both roots', () => {
    expect(crumbsOf({ id: 'music', name: 'songs', path: '/srv/songs' }, ['a'])).toEqual([
      { name: 'Cartelle', href: '/settings/library' },
      { name: 'songs', href: '/settings/library/music' },
      { name: 'a', href: '/settings/library/music/a' }
    ]);
  });

  it('names the type of each entry', () => {
    expect(typeOf(entry('Blu', 'folder', { album_id: 3 }))).toBe('Album');
    expect(typeOf(entry('Pittori', 'folder'))).toBe('Cartella');
    expect(typeOf(entry('01 - Blu.mp3', 'audio'))).toBe('Audio MP3');
    expect(typeOf(entry('cover.jpg', 'other'))).toBe('File JPG');
    expect(typeOf(entry('LEGGIMI', 'other'))).toBe('File');
  });

  it('plays a folder with a track in it or below it, at any depth', () => {
    const folder = (...entries: Entry[]) => ({ path: 'x', entries });
    expect(hasAudio(folder(entry('01.flac', 'audio', { track_id: 4 })))).toBe(true);
    expect(hasAudio(folder(entry('Artista', 'folder', { size: 3000 })))).toBe(true);
    expect(hasAudio(folder(entry('vuota', 'folder'), entry('nuovo.mp3', 'audio')))).toBe(false);
  });

  it('shows the tags read, a dash for a tag the file lacks', () => {
    const fields = tagFields({
      ...tags,
      title: 'Blu',
      artists: ['Pittori', 'Ospite'],
      track: 3,
      track_total: 11,
      disc: 1,
      date: '2020-05-01'
    });
    expect(Object.fromEntries(fields.map((f) => [f.label, f.value]))).toEqual({
      Titolo: 'Blu',
      Artista: 'Pittori, Ospite',
      'Artista album': '',
      Album: '',
      Traccia: '3 di 11',
      Disco: '1',
      Anno: '2020-05-01',
      Genere: ''
    });
    expect(tagFields({ ...tags, year: 2020, date: '2020-05-01' })[6].value).toBe('2020');
  });
});
