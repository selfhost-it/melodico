import { describe, expect, it } from 'vitest';
import { albumLetters, favoritesFirst } from './order';

describe('the order after a favorite edit', () => {
  const rows = [
    { id: 2, group_key: '2', favorite: true },
    { id: 5, group_key: '10', favorite: false },
    { id: 4, group_key: '10', favorite: false },
    { id: 3, group_key: '8', favorite: false },
    { id: 1, group_key: '1', favorite: false }
  ];
  it.each(['added', 'year', 'plays'] as const)(
    'uses numeric %s keys with ids as tie breakers',
    (sort) => {
      const added = favoritesFirst(rows, sort, (a) => a.favorite || a.id === 3);
      expect(added.map((a) => a.id)).toEqual([3, 2, 5, 4, 1]);
      const removed = favoritesFirst(added, sort, () => false);
      expect(removed.map((a) => a.id)).toEqual([5, 4, 3, 2, 1]);
      expect(rows[3].favorite).toBe(false);
    }
  );
  it.each(['title', 'artist'] as const)(
    'uses the binary %s keys provided by the server',
    (sort) => {
      expect(favoritesFirst(rows, sort, () => false).map((a) => a.id)).toEqual([1, 4, 5, 2, 3]);
    }
  );
  it('jumps to the first nonfavorite with the letter, else to its first favorite', () => {
    const names = ['À', 'B', 'a', 'A', 'c'];
    expect(albumLetters(names, rows, true).get('A')).toBe(2);
    expect(albumLetters(names, rows, false).get('A')).toBe(0);
    expect(albumLetters(names.slice(0, 2), rows.slice(0, 2), true).get('A')).toBe(0);
  });
});
