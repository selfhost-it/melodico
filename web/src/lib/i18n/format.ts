import { getLocale, type Locale } from '../paraglide/runtime';

// Localized numbers, dates and durations. Each function takes the language of the
// interface unless told otherwise; called in markup, it follows a change of language. Plurals are
// variants of the messages (web/messages, docs/i18n.md).

const numberFormats = new Map<string, Intl.NumberFormat>();

/** The formatter of `locale` and `options`, made once: a long list formats thousands of numbers. */
export function numberFormat(locale: Locale, options: Intl.NumberFormatOptions): Intl.NumberFormat {
  const key = locale + JSON.stringify(options);
  let format = numberFormats.get(key);
  if (!format) numberFormats.set(key, (format = new Intl.NumberFormat(locale, options)));
  return format;
}

/** A count: "4.812" in Italian, "4,812" in English, grouped from four digits as in the design. */
export function formatNumber(value: number, locale: Locale = getLocale()): string {
  return numberFormat(locale, { useGrouping: 'always' }).format(value);
}

/** A track length on the clock: "4:12", "1:02:03". The same in every language. */
export function formatClock(seconds: number): string {
  const s = Math.max(0, Math.floor(seconds));
  const pad = (n: number) => String(n).padStart(2, '0');
  const [h, m, sec] = [Math.floor(s / 3600), Math.floor((s % 3600) / 60), s % 60];
  return h > 0 ? `${h}:${pad(m)}:${pad(sec)}` : `${m}:${pad(sec)}`;
}

/** A total length in hours and minutes: "2 h 14 min" in Italian, "2 hr 14 min" in English. */
export function formatDuration(seconds: number, locale: Locale = getLocale()): string {
  const minutes = Math.round(Math.max(0, seconds) / 60);
  const [h, m] = [Math.floor(minutes / 60), minutes % 60];
  const unit = (unit: 'hour' | 'minute' | 'second', value: number) =>
    numberFormat(locale, { style: 'unit', unit, unitDisplay: 'short' }).format(value);
  // Under half a minute: seconds, so a short total does not read "0 min".
  if (minutes === 0 && seconds > 0) return unit('second', Math.max(1, Math.round(seconds)));
  if (h === 0) return unit('minute', m);
  return m === 0 ? unit('hour', h) : `${unit('hour', h)} ${unit('minute', m)}`;
}

/** Hours of music, rounded: "< 1" for less than half an hour of music, never a "0" that looks empty. */
export function formatHours(ms: number, locale: Locale = getLocale()): string {
  const hours = Math.round(ms / 3_600_000);
  return hours === 0 && ms > 0 ? '< 1' : formatNumber(hours, locale);
}

const BYTE_UNITS = ['byte', 'kilobyte', 'megabyte', 'gigabyte', 'terabyte'] as const;

/** A size in bytes, in units of 1024: "1,5 GB" in Italian, "1.5 GB" in English. */
export function formatBytes(bytes: number, locale: Locale = getLocale()): string {
  let value = Math.max(0, bytes);
  let unit = 0;
  while (value >= 1024 && unit < BYTE_UNITS.length - 1) {
    value /= 1024;
    unit++;
  }
  return numberFormat(locale, {
    style: 'unit',
    unit: BYTE_UNITS[unit],
    unitDisplay: 'short',
    maximumFractionDigits: unit === 0 ? 0 : 1
  }).format(value);
}

/** A day: "6 dic 2026" in Italian, "Dec 6, 2026" in English. */
export function formatDate(date: Date, locale: Locale = getLocale()): string {
  return new Intl.DateTimeFormat(locale, {
    day: 'numeric',
    month: 'short',
    year: 'numeric'
  }).format(date);
}

const DAY = 86_400_000;

/** Whole calendar days from `now` to `date`, in local time: -1 is yesterday. */
export function calendarDays(date: Date, now: Date): number {
  const midnight = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
  // Rounded: a day with a daylight saving change is 23 or 25 hours long.
  return Math.round((midnight(date) - midnight(now)) / DAY);
}

const relativeUnits: [Intl.RelativeTimeFormatUnit, number][] = [
  ['year', 365 * DAY],
  ['month', 30 * DAY],
  ['week', 7 * DAY],
  ['day', DAY],
  ['hour', 3_600_000],
  ['minute', 60_000],
  ['second', 1000]
];

/** How long ago, or how far ahead: "2 giorni fa", "ieri", "tra 3 ore"; "2 days ago" in English. */
export function formatRelative(date: Date, now = new Date(), locale: Locale = getLocale()): string {
  const diff = date.getTime() - now.getTime();
  const [unit, size] = relativeUnits.find(([, size]) => Math.abs(diff) >= size) ?? ['second', 1000];
  const value = unit === 'day' ? calendarDays(date, now) : Math.round(diff / size);
  // "ieri" and "domani", but "2 giorni fa" rather than "l'altro ieri".
  const numeric = Math.abs(value) <= 1 ? 'auto' : 'always';
  return new Intl.RelativeTimeFormat(locale, { numeric }).format(value, unit);
}

/** A moment with its day: "oggi, 09:42", "ieri, 22:14", "3 dic, 22:14"; "today, 9:42 AM". */
export function formatDayTime(date: Date, now = new Date(), locale: Locale = getLocale()): string {
  const days = calendarDays(date, now);
  const day =
    Math.abs(days) <= 1
      ? new Intl.RelativeTimeFormat(locale, { numeric: 'auto' }).format(days, 'day')
      : new Intl.DateTimeFormat(locale, {
          day: 'numeric',
          month: 'short',
          year: date.getFullYear() === now.getFullYear() ? undefined : 'numeric'
        }).format(date);
  // The short time of each language: "09:42" in Italian, "9:42 AM" in English.
  const time = new Intl.DateTimeFormat(locale, { timeStyle: 'short' }).format(date);
  return `${day}, ${time}`;
}
