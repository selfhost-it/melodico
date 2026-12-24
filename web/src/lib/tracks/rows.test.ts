import { expect, it } from 'vitest';
import { TrackRows } from './rows';
import { all, noSelection, only, range } from './selection';

const items = [60, 35, 91, 73].map((id) => ({ id }));
const pages = [
  { items: items.slice(0, 1) },
  { items: [] },
  { items: items.slice(1, 3) },
  { items: items.slice(3) }
];
const rows = new TrackRows(pages);

it('indexes a cursor chain with short pages and takes a bounded queue in list order', () => {
  expect(new TrackRows([]).length).toBe(0);
  expect(rows.length).toBe(items.length);
  for (const [i, item] of items.entries()) expect(rows.at(i)).toBe(item);
  expect(rows.at(items.length)).toBeUndefined();
  expect(rows.slice(0, 3)).toEqual(items.slice(0, 3));
  expect(rows.slice(1, 501)).toEqual(items.slice(1));
});

it('selects by id in current cursor order, skipping rows absent after a refetch', () => {
  const selection = range(only(rows, 0), rows, 2);
  expect(rows.selected(selection.ids)).toEqual(items.slice(0, 3));
  const updated = new TrackRows([{ items: [items[2], items[3]] }, pages[0]]);
  expect(updated.selected(selection.ids)).toEqual([items[2], items[0]]);
  const every = all(selection, updated);
  expect([...every.ids]).toEqual([91, 73, 60]);
  expect(all(every, updated)).toBe(noSelection);
});
