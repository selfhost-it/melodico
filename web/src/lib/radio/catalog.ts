import { api, keys } from '../api';
import type { components } from '../api/schema';
import { m } from '../paraglide/messages';
import { getLocale } from '../paraglide/runtime';

export type Station = components['schemas']['RadioStation'];
export type Place = components['schemas']['RadioPlace'];
export type Country = components['schemas']['RadioCountry'];
export type Overview = components['schemas']['RadioOverview'];

/** Where the radio page is: the world, a continent, a country of it, or a place of that with a name. */
export type Spot = { continent?: string; country?: string; place?: Place };

/** The query key of the radio: the favorites and the lists below it. */
export const radioKey = keys.radio;

const fail = (error: unknown) => {
  throw error;
};

export async function overview(): Promise<Overview> {
  const { data, error } = await api.GET('/api/radio/overview');
  return data ?? fail(error);
}

/** The places of `country` with the most stations; only the one named `place` when given. */
export async function places(country: string, place?: string): Promise<Place[]> {
  const { data, error } = await api.GET('/api/radio/places', {
    params: { query: { country, place } }
  });
  return data ?? fail(error);
}

/** The spot of `place`: its country, when the place is the stations of the country without one. */
export function spotOf(place: Place): Spot {
  const { continent, countrycode: country } = place;
  return place.place ? { continent, country, place } : { continent, country };
}

/** The spot of the place `place` of `country`, or of the country alone; none without stations. */
export async function spotAt(country: string, place?: string): Promise<Spot | undefined> {
  const [found] = await places(country, place || undefined);
  return found && spotOf(place ? found : { ...found, place: null });
}

/** The country `code` in the overview. */
export function countryOf(overview: Overview, code: string): Country | undefined {
  return overview.continents.flatMap((c) => c.countries).find((c) => c.countrycode === code);
}

/**
 * `spot` in the catalog as it is now, with its `place` as now: a level that left the catalog with an
 * update gives way to the one above.
 */
export function current(overview: Overview, spot: Spot, place?: Place): Spot {
  const { continent, country } = spot;
  const around = overview.continents.find((c) => c.code === continent);
  if (!around) return {};
  if (!country) return spot;
  if (!countryOf(overview, country)) return { continent };
  return spot.place ? { continent, country, place } : spot;
}

/** "363 stazioni in Italia": all the stations of `spot`, heard or not. */
export function total(overview: Overview, spot: Spot): string {
  const { continent, country, place } = spot;
  if (place) return m.radio_total({ count: place.stations, where: m.radio_in_place() });
  if (country) {
    const count = countryOf(overview, country)?.stations ?? 0;
    return m.radio_total({ count, where: within(countryName(country)) });
  }
  if (continent) {
    const count = overview.continents.find((c) => c.code === continent)?.stations ?? 0;
    return m.radio_total({ count, where: within(continentName(continent)) });
  }
  return m.radio_total({ count: overview.stations, where: m.radio_in_world() });
}

// What stands before the countries whose name takes an article, or in Italian "a" instead of "in", with
// its space: "nell’" has none.
const WITHIN: Record<string, [RegExp, string][]> = {
  it: [
    [/^(Stati|Emirati)/, 'negli '],
    [/^(Paesi|Territori|Caraibi) /, 'nei '],
    [/^(Regno|Territorio|Sahara) /, 'nel '],
    [/^(Repubblica|Città|RAS)/, 'nella '],
    [/^Isola /, 'nell’'],
    [
      /^(Isole|Figi|Filippine|Maldive|Seychelles|Bahamas|Comore|Samoa Americane|Svalbard|Terre)/,
      'nelle '
    ],
    [/^(Anguilla|Antigua|Aruba)/, 'ad '],
    [/^(San |Santa |Sant’|Saint|Sint |São )/, 'a '],
    [/^(Cuba|Malta|Cipro|Singapore|Monaco|Taiwan|Haiti|Portorico|Capo Verde|Timor)/, 'a '],
    [/^(Barbados|Bermuda|Curaçao|Gibilterra|Gibuti|Grenada|Guernsey|Jersey|Kiribati)/, 'a '],
    [/^(Mauritius|Mayotte|Montserrat|Riunione|Samoa|Trinidad)/, 'a '],
    [/^(Guam|Nauru|Niue|Palau|Tokelau|Tonga|Tuvalu|Vanuatu|Wallis)/, 'a ']
  ],
  en: [
    [
      /^(United|Isle|Philippines|Bahamas|Maldives|Comoros)|(Republic|Netherlands|Territor(y|ies))$/,
      'in the '
    ],
    [/^(?!South Georgia).*Islands$/, 'in the ']
  ]
};

/** "in Italia", "negli Stati Uniti": `name`, of a country or a continent, after its stations. */
export function within(name: string): string {
  const preposition = WITHIN[getLocale()].find(([names]) => names.test(name))?.[1] ?? 'in ';
  return preposition + name;
}

/** The most stations the server lists at a time (`GET /api/radio/stations`). */
export const LISTED = 60;

/** The stations never heard of `spot`, the most voted first: at most `LISTED`. */
export async function fresh(spot: Spot): Promise<Station[]> {
  const { continent, country } = spot;
  const place = spot.place?.place ?? undefined;
  const { data, error } = await api.GET('/api/radio/stations', {
    params: { query: { continent, country, place, fresh: true } }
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
