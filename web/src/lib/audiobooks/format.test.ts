import { expect, it } from 'vitest';
import { fakeBook } from './fake-book';
import {
  captions,
  primaryLabel,
  heroTitleSize,
  countdown,
  remaining,
  shortStatus,
  titleSize
} from './format';

it('converts only the remaining listening time and labels non-default rates', () => {
  const hour = 3_600_000;
  expect(remaining(hour, 1, 'it')).toBe('mancano 1 h');
  expect(remaining(hour, 1.5, 'it')).toBe('mancano 40 min a 1,5×');
  expect(remaining(hour, 0.75, 'en')).toBe('1 hr 20 min left at 0.75×');
});

it('rounds the chapter countdown up after applying the rate and stops at zero', () => {
  expect(countdown(150001, 2.5, 'it')).toBe('−1:01 a 2,5×');
  expect(countdown(1, 1.25, 'en')).toBe('−0:01 at 1.25×');
  expect(countdown(-10, 1)).toBe('−0:00');
});

it('shows duration, live chapter or percentage, and completion', () => {
  const { book } = fakeBook();
  const state = { status: 'in_progress', position: 3800, idx: 1 } as const;
  expect(shortStatus(book, { ...state, status: 'not_started' })).toBe('20 s');
  expect(shortStatus(book, state)).toBe('Cap. 2 di 2');
  expect(shortStatus({ ...book, chapter_count: 1 }, state)).toBe('19%');
  expect(shortStatus(book, { ...state, status: 'finished' })).toBe('Finito');
});

it('scales placeholder titles with cover width and length', () => {
  expect([14, 15, 22, 23].map((n) => titleSize('a'.repeat(n)))).toEqual([
    '13cqw',
    '11.5cqw',
    '11.5cqw',
    '10cqw'
  ]);
});

it('scales the heading after 22 characters', () => {
  expect(heroTitleSize('a'.repeat(22))).toBe(72);
  expect(heroTitleSize('a'.repeat(23))).toBe(56);
});

it('matches the action and captions to the saved or live book position', () => {
  const detail = fakeBook();
  const { book } = detail;
  const active = {
    status: 'in_progress',
    position: 12000,
    idx: 1,
    selected: false,
    playing: false
  } as const;
  const fresh = { ...active, status: 'not_started', position: 0, idx: 0 } as const;
  const finished = { ...active, status: 'finished', position: 20000 } as const;
  expect(primaryLabel(detail, fresh)).toBe('Inizia');
  expect(captions(book, fresh, 1)).toEqual(['Da iniziare · 2 capitoli', '20 s']);
  expect(primaryLabel(detail, active)).toBe('Riprendi · cap. 2, 0:02');
  expect(captions(book, active, 1)).toEqual(['60% ascoltato · Cap. 2 di 2', 'mancano 8 s']);
  const playing = { ...active, selected: true, playing: true };
  expect(primaryLabel(detail, playing)).toBe('Pausa');
  expect(captions(book, playing, 2)).toEqual(['60% ascoltato · Cap. 2 di 2', 'mancano 4 s a 2×']);
  expect(primaryLabel(detail, finished)).toBe('Riascolta');
  expect(captions(book, finished, 2)).toEqual(['Finito', '20 s ascoltate']);
  // Files are missing, and the place lies past the end of what is left.
  const missing = { ...active, position: 20000 };
  expect(primaryLabel(detail, missing)).toBe('Riprendi');
  expect(captions(book, missing, 1)).toEqual([expect.stringContaining('mancano dei file')]);
  const single = { ...book, chapter_count: 1 };
  expect(captions(single, active, 1)[0]).toBe('60% ascoltato');
  expect(primaryLabel({ ...detail, book: single }, active)).toBe('Riprendi');
});
