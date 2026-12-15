import { describe, expect, test } from 'vitest';
import { fitColumns } from './fit';

describe('fitColumns', () => {
  const columns = [
    { need: 100 },
    { need: 200, rank: 2 },
    { need: 50, rank: 1 },
    { need: 80, rank: 3 },
    { need: 60 }
  ];

  test('shows every column when the width allows', () => {
    expect(fitColumns(columns, 490)).toEqual([true, true, true, true, true]);
  });

  test('hides the columns of the highest ranks first', () => {
    expect(fitColumns(columns, 410)).toEqual([true, true, true, false, true]);
    expect(fitColumns(columns, 300)).toEqual([true, false, true, true, true]);
  });

  test('a column that does not fit leaves its room to the next ones', () => {
    expect(fitColumns(columns, 290)).toEqual([true, false, true, true, true]);
    expect(fitColumns(columns, 240)).toEqual([true, false, true, false, true]);
  });

  test('keeps the columns without a rank, even when they do not fit', () => {
    expect(fitColumns(columns, 100)).toEqual([true, false, false, false, true]);
  });
});
