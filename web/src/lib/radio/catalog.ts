import { api, keys } from '../api';
import type { components } from '../api/schema';
import { m } from '../paraglide/messages';
import { getLocale } from '../paraglide/runtime';

export type Station = components['schemas']['RadioStation'];
export type Place = components['schemas']['RadioPlace'];
export type Overview = components['schemas']['RadioOverview'];

/** Where the radio page is: the world, a continent, or a place of one. */
export type Spot = { continent?: string; place?: Place };

/** The query key of the radio: the favorites and the lists below it. */
export const radioKey = keys.radio;

const fail = (error: unknown) => {
  throw error;
};

export async function overview(): Promise<Overview> {
  const { data, error } = await api.GET('/api/radio/overview');
  return data ?? fail(error);
}

export async function places(continent: string): Promise<Place[]> {
  const { data, error } = await api.GET('/api/radio/places', {
    params: { query: { continent } }
  });
  return data ?? fail(error);
}

/** The place `place` of `country`, empty for the country alone; none when no station is there. */
export async function placeAt(country: string, place: string): Promise<Place | undefined> {
  const { data, error } = await api.GET('/api/radio/places', {
    params: { query: { country, place } }
  });
  return data ? data[0] : fail(error);
}

/** The stations never heard of `spot`, the most voted first. */
export async function fresh(spot: Spot): Promise<Station[]> {
  const where = spot.place
    ? { country: spot.place.countrycode, place: spot.place.place ?? '' }
    : { continent: spot.continent };
  const { data, error } = await api.GET('/api/radio/stations', {
    params: { query: { ...where, fresh: true } }
  });
  return data ?? fail(error);
}

/** The names of the continents, by code. */
export function continentName(code: string): string {
  const names: Record<string, () => string> = {
    AF: m.radio_continent_af,
    AN: m.radio_continent_an,
    AS: m.radio_continent_as,
    EU: m.radio_continent_eu,
    NA: m.radio_continent_na,
    OC: m.radio_continent_oc,
    SA: m.radio_continent_sa
  };
  return names[code]?.() ?? code;
}

const regions = new Map<string, Intl.DisplayNames>();

/** The name of the country `code` in the language of the interface. */
export function countryName(code: string): string {
  const locale = getLocale();
  let names = regions.get(locale);
  if (!names) regions.set(locale, (names = new Intl.DisplayNames([locale], { type: 'region' })));
  try {
    return names.of(code) ?? code;
  } catch {
    return code;
  }
}

/** A place as the radio writes it: "Boston, Stati Uniti", or the country alone. */
export function placeName(place: { countrycode: string; place?: string | null }): string {
  if (!place.countrycode) return place.place ?? '';
  const country = countryName(place.countrycode);
  return place.place ? `${place.place}, ${country}` : country;
}

/** Where a station is: "Lazio · Italia", or the country alone. */
export function whereOf(station: Station): string {
  const country = station.countrycode && countryName(station.countrycode);
  return [station.place, country].filter(Boolean).join(' · ');
}

/** The song of a title on air: most stations write "Artist - Track"; else the title is the track. */
export function songOf(title: string): { artist: string; track: string } {
  const at = title.indexOf(' - ');
  const [artist, track] = [title.slice(0, at).trim(), title.slice(at + 3).trim()];
  return at > 0 && artist && track ? { artist, track } : { artist: '', track: title };
}

/** The genre of a station: its first tag, with a capital letter. */
export function genreOf(station: Station): string {
  const tag = station.tags.split(',')[0]?.trim() ?? '';
  return tag.charAt(0).toLocaleUpperCase(getLocale()) + tag.slice(1);
}

/** "AAC 128 kbps", or what of it the station tells. */
export function formatOf(station: Station): string {
  const rate = station.bitrate > 0 ? m.radio_bitrate({ kbps: station.bitrate }) : '';
  return [station.codec, rate].filter(Boolean).join(' ');
}

/** The genres of `stations`, the most common first, at most `limit`. */
export function genres(stations: Station[], limit = 6): string[] {
  const counts = new Map<string, number>();
  for (const station of stations) {
    const genre = genreOf(station);
    if (genre) counts.set(genre, (counts.get(genre) ?? 0) + 1);
  }
  return [...counts]
    .sort(([a, x], [b, y]) => y - x || a.localeCompare(b))
    .slice(0, limit)
    .map(([genre]) => genre);
}

/** The logo of a station, as the server keeps it (docs/radio.md, "Logos"). */
export function logoOf(id: string): string {
  return `/api/radio/stations/${encodeURIComponent(id)}/logo`;
}

/** The same place: one country and one place, or none. */
export function samePlace(a: Place | undefined, b: Place | undefined): boolean {
  return !!a && !!b && a.countrycode === b.countrycode && (a.place ?? null) === (b.place ?? null);
}
