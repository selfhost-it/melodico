import { describe, expect, it } from 'vitest';
import { all, click, noSelection, only, range, toggle } from './selection';

const rows = [10, 11, 12, 13, 14].map((id) => ({ id }));
const ids = (s: { ids: ReadonlySet<number> }) => [...s.ids].sort();

describe('the selection of tracks', () => {
  it('selects the row clicked alone', () => {
    const s = only(rows, 1);
    expect(ids(only(rows, 3))).toEqual([13]);
    expect(s.anchor?.index).toBe(1);
  });

  it('toggles a row and keeps the others', () => {
    const s = toggle(only(rows, 1), rows, 3);
    expect(ids(s)).toEqual([11, 13]);
    expect(s.anchor?.index).toBe(3);
    expect(ids(toggle(s, rows, 1))).toEqual([13]);
  });

  it('selects the range from the anchor, both ways', () => {
    expect(ids(range(only(rows, 1), rows, 3))).toEqual([11, 12, 13]);
    expect(ids(range(only(rows, 3), rows, 0))).toEqual([10, 11, 12, 13]);
    // A new range from the same anchor replaces the old one.
    const s = range(only(rows, 2), rows, 4);
    expect(ids(range(s, rows, 1))).toEqual([11, 12]);
    expect(range(s, rows, 1).anchor?.index).toBe(2);
  });

  it('relocates the anchor across reordering and falls back to focus when it disappears', () => {
    const changed = [rows[1], rows[2], rows[0], rows[3]];
    const moved = range(only(rows, 0), changed, 3);
    expect(ids(moved)).toEqual([10, 13]);
    expect(moved.anchor).toEqual({ id: 10, index: 2 });
    expect(ids(range(moved, rows.slice(1), 2, { from: 1 }))).toEqual([12, 13]);
  });

  it('adds a range to the selection with add', () => {
    const s = toggle(only(rows, 0), rows, 3);
    expect(ids(range(s, rows, 4, { add: true }))).toEqual([10, 13, 14]);
  });

  it('starts a range at the focused row without an anchor', () => {
    expect(ids(range(noSelection, rows, 2, { from: 1 }))).toEqual([11, 12]);
  });

  it('selects every row, or none when all are in', () => {
    const every = all(only(rows, 2), rows);
    expect(ids(every)).toEqual([10, 11, 12, 13, 14]);
    expect(all(every, rows).ids.size).toBe(0);
  });

  it('reads a click with its keys', () => {
    const s = only(rows, 1);
    expect(ids(click(s, rows, 3))).toEqual([13]);
    expect(ids(click(s, rows, 3, { keep: true }))).toEqual([11, 13]);
    expect(ids(click(s, rows, 3, { shift: true }))).toEqual([11, 12, 13]);
    expect(ids(click(toggle(s, rows, 4), rows, 0, { shift: true, keep: true }))).toEqual([
      10, 11, 12, 13, 14
    ]);
  });
});
