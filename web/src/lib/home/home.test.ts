import { describe, expect, it } from 'vitest';
import {
  genreSlices,
  weekLine,
  albumCover,
  bookStats,
  dayTotals,
  formatChange,
  greeting,
  heatLevel,
  mixText,
  peakHour,
  playlistShelf,
  shelfBooks,
  peakText,
  weekdays,
  welcome,
  type Mix
} from './home';

// The messages of the tests are in Italian, the base language.
describe('greeting', () => {
  it('changes at noon and at 18, as in the design', () => {
    expect([0, 11, 12, 17, 18, 23].map(greeting)).toEqual([
      'Buongiorno',
      'Buongiorno',
      'Buon pomeriggio',
      'Buon pomeriggio',
      'Buonasera',
      'Buonasera'
    ]);
  });
});

describe('mixText', () => {
  const mix = (kind: Mix['kind'], artist?: string): Mix => ({
    kind,
    artist: artist ? { id: 3, name: artist } : null,
    covers: [],
    track_count: 10
  });

  it('names each mix with its line and its badge', () => {
    expect(mixText(mix('five_stars'))).toEqual({
      title: 'Solo 5 stelle',
      hint: 'I brani a cui hai dato il voto più alto',
      badge: 'Dai tuoi voti'
    });
    expect(mixText(mix('unplayed')).badge).toBe('Da scoprire');
    expect(mixText(mix('artist_radio', 'Halcyon Drive')).title).toBe('Radio di Halcyon Drive');
  });
});

describe('albumCover', () => {
  it('versions the cover with its hash, and gives none without one', () => {
    expect(albumCover(7, 'ab12', 256)).toBe('/api/images/album/7?size=256&v=ab12');
    expect(albumCover(7, null, 512)).toBeUndefined();
  });
});

describe('heatLevel', () => {
  it('shades a cell against the busiest hour, an hour with a play at least 1', () => {
    expect([0, 1, 25, 26, 50, 75, 99, 100].map((n) => heatLevel(n, 100))).toEqual([
      0, 1, 1, 2, 2, 3, 4, 4
    ]);
    expect(heatLevel(0, 0)).toBe(0);
  });
});

describe('dayTotals', () => {
  it('sums each day and finds its busiest hour, the earliest on a tie', () => {
    const day = (minutes: Record<number, number>) =>
      Array.from({ length: 24 }, (_, h) => minutes[h] ?? 0);
    expect(dayTotals([day({ 8: 2, 21: 5 }), day({}), day({ 9: 3, 22: 3 })])).toEqual([
      { minutes: 7, hour: 21 },
      { minutes: 0, hour: null },
      { minutes: 6, hour: 9 }
    ]);
  });
});

describe('weekdays', () => {
  it('starts on Monday in the language asked', () => {
    expect(weekdays('narrow', 'it')).toEqual(['L', 'M', 'M', 'G', 'V', 'S', 'D']);
    expect(weekdays('long', 'en')[0]).toBe('Monday');
  });
});

describe('the peak and the week', () => {
  it('says the end of the peak at midnight as 24', () => {
    expect(peakHour(0)).toBe(0);
    expect(peakHour(0, true)).toBe(24);
    expect(peakHour(23, true)).toBe(23);
  });

  it('says one o’clock as "l’una" in Italian', () => {
    expect(peakText({ period: 'night', start_hour: 22, end_hour: 1 })).toBe(
      'la notte, tra le 22 e l’una'
    );
    expect(peakText({ period: 'night', start_hour: 1, end_hour: 4 })).toBe(
      'la notte, tra l’una e le 4'
    );
    expect(peakText({ period: 'evening', start_hour: 21, end_hour: 0 })).toBe(
      'la sera, tra le 21 e le 24'
    );
  });

  it('signs the change of the week', () => {
    expect([18, -5, 0].map(formatChange)).toEqual(['+18%', '−5%', '0%']);
  });
});

it('includes an unfinished audiobook in the greeting with or without new albums', () => {
  expect(welcome(0, true)).toBe('Hai un audiolibro a metà.');
  expect(welcome(1, true)).toBe('Hai 1 album nuovo dall’ultima scansione e un audiolibro a metà.');
  expect(welcome(3, true)).toBe('Hai 3 album nuovi dall’ultima scansione e un audiolibro a metà.');
  expect(welcome(0, false)).toBe('Nessun album nuovo dall’ultima scansione.');
  expect(welcome(1, false)).toBe('Hai 1 album nuovo dall’ultima scansione.');
});

it('reports absolute time remaining and one-based chapters using live or saved progress', () => {
  const book = { duration_ms: 20000, progress: { position_ms: 12345, chapter_idx: 6 } };
  expect(bookStats(book)).toEqual({ position: 12345, number: 7, remaining: 7655 });
  expect(bookStats(book, { position: 0, chapter: { idx: 0 } })).toEqual({
    position: 0,
    number: 1,
    remaining: 20000
  });
  expect(bookStats(book, { position: 20000, chapter: { idx: 8 } }).remaining).toBe(0);
});

it('places the last measured day on a fixed Monday to Sunday scale and closes the area', () => {
  const chart = weekLine([1, 0, 2, 0, 0, 0, 0], 2, 300);
  expect(chart.dots).toEqual([
    { x: 0, y: 47 },
    { x: 50, y: 82 },
    { x: 100, y: 12 }
  ]);
  expect(chart.end).toEqual({ x: 100, y: 12 });
  expect(chart.area).toBe('M0,90 L0,47 50,82 100,12 L100,90 Z');
  expect(weekLine([0, 0], 1, 300).line).toBe('0,82 50,82');
});

it('preserves five named genres, grouping the tail only when there are more', () => {
  const rows = [3, 2, 2, 1, 1].map((plays, i) => ({ name: String(i), plays }));
  const five = genreSlices(rows, 9);
  expect(five.map((s) => s.name)).toEqual(['0', '1', '2', '3', '4']);
  expect(five.map((s) => s.percent)).toEqual([34, 22, 22, 11, 11]);
  const many = genreSlices(rows, 12);
  expect(many.map((s) => s.name)).toEqual(['0', '1', '2', '3', null]);
  expect(many.at(-1)?.percent).toBe(33);
  expect(many.reduce((sum, s) => sum + s.percent, 0)).toBe(100);
  expect(genreSlices([], 0)).toEqual([]);
});

it('features one playlist and reserves space for the other mixes and creation', () => {
  const mixes = ['a', 'b', 'c'];
  const lists = (playlists: number[], canCreate = true) =>
    playlistShelf({ playlists, mixes, canCreate });
  expect(lists([1, 2, 3, 4])).toEqual({
    first: 1,
    createLarge: false,
    others: [2, 3, 4],
    mixes: ['b', 'c'],
    createLast: true
  });
  expect(lists([])).toMatchObject({ createLarge: true, createLast: false, mixes: ['b', 'c'] });
  expect(lists([1], false)).toMatchObject({ createLarge: false, createLast: false });
  expect(lists([], false)).toMatchObject({ createLarge: false, createLast: false });
  const full = lists([1, 2, 3, 4, 5, 6, 7, 8]);
  expect(full.others.length + full.mixes.length + Number(full.createLast)).toBe(6);
});

it('shows up to seven distinct books, unfinished first and finished last', () => {
  const books = (...ids: number[]) => ids.map((id) => ({ id }));
  expect(shelfBooks(books(4, 2), books(1, 3, 7), books(4, 6, 5, 8))).toEqual(
    books(4, 2, 1, 3, 7, 6, 5)
  );
  expect(shelfBooks([], books(1), books(2))).toEqual(books(1, 2));
});
