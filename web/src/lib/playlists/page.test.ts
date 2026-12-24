import { describe, expect, it } from 'vitest';
import { addedOn, headMeta, keyMove, moved, queueIndex, tracksIn } from './page';

// The messages of the tests are in Italian, the base language.
describe('headMeta', () => {
  it('tells whose the playlist is, its tracks and how long it lasts', () => {
    const mine = { mine: true, owner: 'Giulia', track_count: 12, duration_ms: 48 * 60_000 };
    expect(headMeta(mine)).toBe('Creata da te · 12 brani · 48 min');
    expect(headMeta({ ...mine, mine: false, owner: 'Marco' })).toMatch(/^di Marco · 12 brani · /);
  });

  it('says that a smart playlist updates itself', () => {
    const smart = {
      mine: true,
      owner: 'Giulia',
      kind: 'smart',
      track_count: 1,
      duration_ms: 60_000
    };
    expect(headMeta(smart)).toBe('Creata da te · 1 brano · 1 min · Si aggiorna da sola');
  });
});

describe('addedOn', () => {
  it('gives the day, the short month and the year', () => {
    expect(addedOn(new Date(2026, 11, 6, 12).getTime() / 1000, 'it')).toBe('6 dic 2026');
  });
});

describe('keyMove', () => {
  const key = (key: string, altKey = true) => ({
    key,
    altKey,
    ctrlKey: false,
    metaKey: false,
    shiftKey: false
  });

  it('moves up and down with Alt, never past the ends', () => {
    expect(keyMove(key('ArrowUp'), 2, 5)).toBe(1);
    expect(keyMove(key('ArrowDown'), 2, 5)).toBe(3);
    expect(keyMove(key('ArrowUp'), 0, 5)).toBeUndefined();
    expect(keyMove(key('ArrowDown'), 4, 5)).toBeUndefined();
  });

  it('ignores the arrows without Alt and the other keys', () => {
    expect(keyMove(key('ArrowUp', false), 2, 5)).toBeUndefined();
    expect(keyMove(key('Enter'), 2, 5)).toBeUndefined();
  });
});

describe('moved', () => {
  it('moves one item and keeps the others in order', () => {
    expect(moved(['a', 'b', 'c', 'd'], 3, 0)).toEqual(['d', 'a', 'b', 'c']);
    expect(moved(['a', 'b', 'c', 'd'], 1, 2)).toEqual(['a', 'c', 'b', 'd']);
  });
});

describe('tracksIn', () => {
  it('keeps the tracks still in the library, in order', () => {
    const entries = [{ track: 'a' }, { track: null }, {}, { track: 'b' }];
    expect(tracksIn(entries)).toEqual(['a', 'b']);
  });
});

it('starts at the requested occurrence, skipping missing tracks', () => {
  const song = { id: 1 };
  const entries = [{ track: song }, { track: null }, {}, { track: song }];
  expect(queueIndex(entries, 0)).toBe(0);
  expect(queueIndex(entries, 1)).toBeUndefined();
  expect(queueIndex(entries, 2)).toBeUndefined();
  expect(queueIndex(entries, 3)).toBe(1);
  expect(queueIndex(entries, 4)).toBeUndefined();
  expect(tracksIn(entries)).toEqual([song, song]);
});
