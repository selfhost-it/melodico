import { expect, it } from 'vitest';
import {
  allGeneric,
  chapterLabel,
  chapterSummary,
  chapterTitle,
  isGeneric,
  window
} from './chapters';
import { fakeBook } from './fake-book';

it('localizes numbered placeholders by their position, preserving real titles', () => {
  for (const title of [
    ' Chapter 9 ',
    'Track 09',
    'Capitolo 9',
    'Traccia 9',
    'Cap. 9',
    'CH. 9',
    'cap9',
    '07'
  ]) {
    expect(isGeneric(title)).toBe(true);
    expect(chapterTitle({ ...fakeBook().chapters[1], title })).toBe('Capitolo 2');
  }
  for (const title of ['Chapter', 'Cap. 01-03', 'Chapter 1: Dawn', 'Prologue']) {
    expect(isGeneric(title)).toBe(false);
  }
  const detail = fakeBook();
  expect(allGeneric(detail.chapters)).toBe(true);
  expect(chapterSummary(detail)).toBe(
    '2 capitoli · 20 s · titoli dei capitoli non presenti nel file'
  );
  const ch = detail.chapters[1];
  expect(chapterLabel(ch, true, false, 12000, false)).toBe('Riprendi il capitolo 2, da 0:02');
  ch.title = 'Crossing';
  expect(chapterSummary(detail)).toBe('2 capitoli · 20 s');
  expect(chapterLabel(ch, false, true, 20000, false)).toBe(
    "Ascolta dall'inizio il capitolo 2: Crossing, già ascoltato"
  );
});

it('starts two chapters back only while in progress, without padding at the end', () => {
  expect(window(24, 6, 'in_progress', false)).toEqual({ start: 4, end: 16 });
  expect(window(24, 1, 'in_progress', false)).toEqual({ start: 0, end: 12 });
  expect(window(24, 23, 'in_progress', false)).toEqual({ start: 21, end: 24 });
  expect(window(24, 6, 'in_progress', true)).toEqual({ start: 0, end: 24 });
  expect(window(24, 23, 'finished', false)).toEqual({ start: 0, end: 12 });
  expect(window(3, 0, 'not_started', false)).toEqual({ start: 0, end: 3 });
});
