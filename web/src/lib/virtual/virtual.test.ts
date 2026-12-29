import { describe, expect, test } from 'vitest';
import { columnsFor } from './grid';
import { nextIndex, tabStop } from './keys';
import { ALPHABET, firstIndexByLetter, letterOf } from './letters';
import { rowWindow } from './rows';

describe('rowWindow', () => {
  const indexes = (...args: Parameters<typeof rowWindow>) => rowWindow(...args).map((r) => r.index);

  test('shows the rows of the viewport and the overscan on each side', () => {
    expect(indexes(0, 560, 56, 1000, 3)).toEqual([...Array(13).keys()]);
    expect(rowWindow(5600, 560, 56, 1000, 3)[0]).toMatchObject({ index: 97, start: 5432 });
    expect(indexes(5600 + 28, 560, 56, 1000, 0)).toEqual([...Array(11).keys()].map((i) => i + 100));
  });

  test('keeps focus and click targets stable when scrolling exposes a partial row', () => {
    const bottom = rowWindow(501 * 56 - 435, 435, 56, 1000, 3);
    const centered = rowWindow(502.5 * 56 - 435 / 2, 435, 56, 1000, 3, bottom);
    expect(bottom).toHaveLength(14);
    expect(centered).toHaveLength(15);
    for (const window of [bottom, centered]) {
      expect(new Set(window.map((r) => r.key)).size).toBe(window.length);
    }
    const keys = new Map(bottom.map((r) => [r.index, r.key]));
    for (const row of centered) {
      if (keys.has(row.index)) expect(row.key).toBe(keys.get(row.index));
    }
  });

  test('a one-pixel resize preserves every overlapping row', () => {
    const top = 499 * 56 + 10;
    const before = rowWindow(top, 448, 56, 1000, 3);
    const after = rowWindow(top, 449, 56, 1000, 3, before);
    expect(after).toEqual(before);
  });

  test('a jump reuses off-screen rows except for the focused control', () => {
    const first = rowWindow(0, 560, 56, 1000, 0);
    const last = rowWindow(990 * 56, 560, 56, 1000, 0, first, 3);
    const keys = new Set(last.map((r) => r.key));
    expect(keys.size).toBe(10);
    for (const row of first) expect(keys.has(row.key)).toBe(row.index !== 3);
  });

  test('stops at the ends of the list', () => {
    expect(indexes(0, 560, 56, 4, 3)).toEqual([0, 1, 2, 3]);
    expect(indexes(56 * 995, 560, 56, 1000, 3).at(-1)).toBe(999);
    expect(indexes(0, 560, 56, 0, 3)).toEqual([]);
    // A list that got shorter before the scroll position followed: its end.
    expect(indexes(56 * 900, 560, 56, 10, 3)).toEqual([...Array(10).keys()]);
    expect(indexes(56 * 900, 560, 56, 100, 0).at(-1)).toBe(99);
  });
});

describe('columnsFor', () => {
  test('fits as many cells as the width allows', () => {
    expect(columnsFor(188, 188, 24)).toBe(1);
    expect(columnsFor(400, 188, 24)).toBe(2);
    expect(columnsFor(1000, 188, 24)).toBe(4);
    expect(columnsFor(1036, 188, 24)).toBe(5);
  });

  test('never goes below one column', () => {
    expect(columnsFor(0, 188, 24)).toBe(1);
    expect(columnsFor(100, 188, 24)).toBe(1);
  });
});

describe('nextIndex', () => {
  // 10 items in rows of 4: 0-3, 4-7, 8-9.
  const move = (key: string, index: number) => nextIndex(key, index, 10, 4, 2);

  test('arrows move in the grid and stop at its edges', () => {
    expect(move('ArrowRight', 0)).toBe(1);
    expect(move('ArrowRight', 9)).toBe(9);
    expect(move('ArrowLeft', 4)).toBe(3);
    expect(move('ArrowLeft', 0)).toBe(0);
    expect(move('ArrowDown', 1)).toBe(5);
    expect(move('ArrowDown', 6)).toBe(9);
    expect(move('ArrowDown', 8)).toBe(8);
    expect(move('ArrowUp', 9)).toBe(5);
    expect(move('ArrowUp', 2)).toBe(2);
  });

  test('pages move by the rows on screen, Home and End to the ends', () => {
    expect(move('PageDown', 1)).toBe(9);
    expect(move('PageDown', 9)).toBe(9);
    expect(move('PageUp', 9)).toBe(1);
    expect(move('PageUp', 6)).toBe(2);
    expect(move('Home', 7)).toBe(0);
    expect(move('End', 2)).toBe(9);
  });

  test('a table ignores left and right; other keys and empty lists move nothing', () => {
    expect(nextIndex('ArrowRight', 3, 10, 1, 5)).toBeNull();
    expect(nextIndex('ArrowDown', 3, 10, 1, 5)).toBe(4);
    expect(nextIndex('PageDown', 3, 10, 1, 5)).toBe(8);
    expect(move('Enter', 3)).toBeNull();
    expect(nextIndex('ArrowDown', 0, 0, 4, 2)).toBeNull();
  });
});

describe('tabStop', () => {
  test('keeps the active item in range, else falls back to the first one rendered', () => {
    expect(tabStop(5, 4, 8)).toBe(5);
    expect(tabStop(2, 4, 8)).toBe(4);
    expect(tabStop(8, 4, 8)).toBe(4);
    // Grid of 4 columns cut from 12 to 10 items with item 11 active: rows 0-2 render, 11 is gone.
    expect(tabStop(11, 0, Math.min(12, 10))).toBe(0);
  });
});

describe('letters', () => {
  test('letterOf folds accents and case, and puts the rest under #', () => {
    expect(letterOf('Élan')).toBe('E');
    expect(letterOf('  òpera')).toBe('O');
    expect(letterOf('zero')).toBe('Z');
    expect(letterOf('99 Luftballons')).toBe('#');
    expect(letterOf('Ørsted')).toBe('#');
    expect(letterOf('Ｓｉｇｕｒ')).toBe('S');
    expect(letterOf('')).toBe('#');
  });

  test('firstIndexByLetter finds the first name of each letter', () => {
    const first = firstIndexByLetter(['1999', 'Abba', 'Air', 'Ébène', 'Eels']);
    expect([...first]).toEqual([
      ['#', 0],
      ['A', 1],
      ['E', 3]
    ]);
    expect(ALPHABET).toHaveLength(27);
  });
});
