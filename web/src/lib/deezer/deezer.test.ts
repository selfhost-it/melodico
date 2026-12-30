import { describe, expect, it } from 'vitest';
import {
  coverOf,
  fieldLabel,
  metaOf,
  move,
  outcomeLabel,
  searchable,
  tone,
  valueOf,
  type Found
} from './deezer';

const found: Found = {
  id: 13,
  title: 'Neon Tide',
  artist: 'Halcyon Drive',
  release_date: '2024-03-01',
  record_type: 'album',
  label: 'Synth Records',
  track_count: 8,
  duration: 1800,
  score: 92,
  same_durations: 8,
  has_cover: true
};

describe('searchable', () => {
  it('needs Deezer and an admin with Music access', () => {
    const editor: Parameters<typeof searchable>[0] = { role: 'admin', libraries: ['music'] };
    expect(searchable(editor, { deezer: true })).toBe(true);
    expect(searchable(editor, { deezer: false })).toBe(false);
    expect(searchable({ ...editor, role: 'user' }, { deezer: true })).toBe(false);
    expect(searchable({ ...editor, libraries: ['audiobooks'] }, { deezer: true })).toBe(false);
    expect(searchable(undefined, { deezer: true })).toBe(false);
    expect(searchable(editor, undefined)).toBe(false);
  });
});

describe('tone', () => {
  it('follows the thresholds of the design', () => {
    expect([100, 85, 84, 50, 49, 0].map(tone)).toEqual([
      'high',
      'high',
      'mid',
      'mid',
      'low',
      'low'
    ]);
  });
});

describe('metaOf', () => {
  it('joins year, kind, tracks and label', () => {
    expect(metaOf(found)).toBe('2024 · Album · 8 brani · Synth Records');
  });

  it('leaves out what Deezer does not say', () => {
    const bare = {
      ...found,
      release_date: null,
      record_type: 'compile',
      label: null,
      track_count: 1
    };
    expect(metaOf(bare)).toBe('Raccolta · 1 brano');
  });
});

describe('coverOf', () => {
  it('names the cover the server keeps, if there is one', () => {
    expect(coverOf(found)).toBe('/api/deezer/albums/13/cover?size=128');
    expect(coverOf({ ...found, has_cover: false })).toBeUndefined();
  });
});

describe('move', () => {
  it('moves like a radio group and wraps around', () => {
    expect(move(0, 'ArrowDown', 3)).toBe(1);
    expect(move(2, 'ArrowRight', 3)).toBe(0);
    expect(move(0, 'ArrowUp', 3)).toBe(2);
    expect(move(1, 'ArrowLeft', 3)).toBe(0);
    expect(move(1, 'Home', 3)).toBe(0);
    expect(move(0, 'End', 3)).toBe(2);
    expect(move(0, 'Enter', 3)).toBeUndefined();
    expect(move(0, 'ArrowDown', 0)).toBeUndefined();
  });
});

describe('valueOf', () => {
  it('writes a release date in words, as precise as it is', () => {
    expect(valueOf('release_date', '2024-03-15')).toBe('15 marzo 2024');
    expect(valueOf('release_date', '2024-03')).toBe('marzo 2024');
    expect(valueOf('release_date', '2024')).toBe('2024');
  });

  it('leaves the other fields as they are, and empty is undefined', () => {
    expect(valueOf('title', '2024-03-15')).toBe('2024-03-15');
    expect(valueOf('genres', 'Jazz, Soul')).toBe('Jazz, Soul');
    expect(valueOf('label', null)).toBeUndefined();
    expect(valueOf('label', '')).toBeUndefined();
  });
});

describe('labels of the table', () => {
  it('name the fields and the outcomes as the design does', () => {
    expect(fieldLabel('track_count')).toBe('Brani');
    expect(fieldLabel('release_date')).toBe('Data di uscita');
    expect((['same', 'kept', 'replaced', 'added'] as const).map(outcomeLabel)).toEqual([
      'Uguale',
      'Resta il tuo',
      'Sostituito',
      'Aggiunto'
    ]);
  });
});
