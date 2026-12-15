import { describe, expect, it } from 'vitest';
import { m } from '../paraglide/messages';
import {
  formatBytes,
  formatClock,
  formatDate,
  formatDayTime,
  formatDuration,
  formatHours,
  formatNumber,
  formatRelative
} from './format';

// Local times: the results do not depend on the time zone of the machine.
const now = new Date(2026, 11, 8, 10, 0);

describe('formats in Italian and English', () => {
  it('groups numbers from four digits', () => {
    expect(formatNumber(4812, 'it')).toBe('4.812');
    expect(formatNumber(4812, 'en')).toBe('4,812');
    expect(formatNumber(12, 'it')).toBe('12');
  });

  it('writes the plurals with the numbers', () => {
    expect(m.plays_count({ count: 4812 }, { locale: 'it' })).toBe('4.812 ascolti');
    expect(m.plays_count({ count: 4812 }, { locale: 'en' })).toBe('4,812 plays');
    expect(m.tracks_count({ count: 1 }, { locale: 'it' })).toBe('1 brano');
    expect(m.tracks_count({ count: 0 }, { locale: 'it' })).toBe('0 brani');
    expect(m.tracks_count({ count: 1 }, { locale: 'en' })).toBe('1 track');
    expect(m.tracks_count({ count: 12 }, { locale: 'en' })).toBe('12 tracks');
  });

  it('writes the clock of a track', () => {
    expect(formatClock(252)).toBe('4:12');
    expect(formatClock(59.9)).toBe('0:59');
    expect(formatClock(3723)).toBe('1:02:03');
  });

  it('writes long durations in hours and minutes', () => {
    expect(formatDuration(2 * 3600 + 14 * 60, 'it')).toBe('2 h 14 min');
    expect(formatDuration(2 * 3600 + 14 * 60, 'en')).toBe('2 hr 14 min');
    expect(formatDuration(45 * 60, 'it')).toBe('45 min');
    expect(formatDuration(3600, 'en')).toBe('1 hr');
  });

  it('never rounds a short total to zero', () => {
    expect(formatDuration(13, 'en')).toBe('13 sec');
    expect(formatDuration(13, 'it')).toMatch(/^13 s/);
    expect(formatDuration(0.4, 'en')).toBe('1 sec');
    expect(formatDuration(0, 'it')).toBe('0 min');
    expect(formatHours(21 * 60_000, 'it')).toBe('< 1');
    expect(formatHours(0, 'it')).toBe('0');
    expect(formatHours(5_400_000 * 2, 'en')).toBe('3');
    expect(formatHours(3_000 * 3_600_000, 'it')).toBe('3.000');
  });

  it('writes relative dates', () => {
    const daysAgo = (n: number) => new Date(2026, 11, 8 - n, 21, 0);
    expect(formatRelative(daysAgo(2), now, 'it')).toBe('2 giorni fa');
    expect(formatRelative(daysAgo(2), now, 'en')).toBe('2 days ago');
    // Under a day: hours, even across midnight.
    expect(formatRelative(daysAgo(1), now, 'it')).toBe('13 ore fa');
    const yesterday = new Date(2026, 11, 7, 8, 0);
    expect(formatRelative(yesterday, now, 'it')).toBe('ieri');
    expect(formatRelative(yesterday, now, 'en')).toBe('yesterday');
    expect(formatRelative(new Date(2026, 11, 8, 7, 0), now, 'it')).toBe('3 ore fa');
    expect(formatRelative(new Date(2026, 11, 8, 13, 0), now, 'en')).toBe('in 3 hours');
  });

  it('writes the day and time of the last sign-in', () => {
    const yesterday = new Date(2026, 11, 7, 22, 14);
    expect(m.last_seen({ when: formatDayTime(yesterday, now, 'it') }, { locale: 'it' })).toBe(
      'Ultimo accesso ieri, 22:14'
    );
    expect(m.last_seen({ when: formatDayTime(yesterday, now, 'en') }, { locale: 'en' })).toMatch(
      /^Last seen yesterday, 10:14\sPM$/
    );
    expect(formatDayTime(new Date(2026, 11, 8, 9, 42), now, 'it')).toBe('oggi, 09:42');
    expect(formatDayTime(new Date(2026, 11, 8, 9, 42), now, 'en')).toMatch(/^today, 9:42\sAM$/);
    expect(formatDayTime(new Date(2026, 11, 3, 22, 14), now, 'it')).toBe('3 dic, 22:14');
    expect(formatDayTime(new Date(2025, 11, 3, 22, 14), now, 'en')).toMatch(
      /^Dec 3, 2025, 10:14\sPM$/
    );
  });

  it('writes sizes in units of 1024', () => {
    expect(formatBytes(1536, 'en')).toBe('1.5 kB');
    expect(formatBytes(1.5 * 1024 ** 3, 'it')).toBe('1,5 GB');
    expect(formatBytes(3 * 1024 ** 2, 'en')).toBe('3 MB');
  });

  it('writes a day with its year', () => {
    expect(formatDate(new Date(2026, 11, 6), 'it')).toBe('6 dic 2026');
    expect(formatDate(new Date(2026, 11, 6), 'en')).toBe('Dec 6, 2026');
  });
});
