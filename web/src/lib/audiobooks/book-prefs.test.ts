import { afterEach, expect, it, vi } from 'vitest';
import { BookPreferences } from './book-prefs';
import { fakeBook } from './fake-book';
import { destination } from './navigation';

afterEach(() => {
  vi.unstubAllGlobals();
});

const settings = { book_speed: 1.2, book_skip_back: 30, book_skip_forward: 60 } as const;

it('remembers the initial speed and later choices per account and book across reloads', () => {
  const values = new Map<string, string>();
  vi.stubGlobal('localStorage', {
    getItem: (key: string) => values.get(key),
    setItem: (key: string, value: string) => values.set(key, value)
  });
  const { book } = fakeBook();
  const fresh = { ...book, progress: null };
  const reader = new BookPreferences(1, () => settings);
  expect(reader.speedFor(fresh)).toBe(1.2);
  reader.remember(book.id, reader.speedFor(fresh));
  const reload = new BookPreferences(1, () => ({ ...settings, book_speed: 2 }));
  expect(reload.speedFor(book)).toBe(1.2);
  expect(reload.speedFor({ ...fresh, id: 8 })).toBe(2);
  reload.remember(book.id, 0.8);
  expect(new BookPreferences(1).speedFor(book)).toBe(0.8);
  expect(new BookPreferences(2, () => settings).speedFor(book)).toBe(1.2);
});

it('ignores unsupported speeds and keeps choices when storage is blocked', () => {
  const { book } = fakeBook();
  const reader = new BookPreferences(1);
  vi.stubGlobal('localStorage', {
    getItem: () => '2.5',
    setItem: () => {
      throw new Error('blocked');
    }
  });
  expect(reader.speedFor(book)).toBe(1);
  reader.remember(book.id, 1.5);
  reader.remember(book.id, 2.5);
  expect(reader.speedFor(book)).toBe(1.5);
});

it('uses the current skips in book time across chapters and clamps at both ends', () => {
  const detail = fakeBook();
  detail.book.duration_ms = 180_000;
  let configured = false;
  const reader = new BookPreferences(1, () => (configured ? settings : undefined));
  expect(reader.skips).toEqual({ back: 15, forward: 30 });
  configured = true;
  expect(destination(detail, 50_000, 'back', reader.skips)).toBe(20_000);
  expect(destination(detail, 5_000, 'forward', reader.skips)).toBe(65_000);
  expect(destination(detail, 5_000, 'back', reader.skips)).toBe(0);
  expect(destination(detail, 130_000, 'forward', reader.skips)).toBe(180_000);
});
