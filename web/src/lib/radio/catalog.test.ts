import { describe, expect, it } from 'vitest';
import {
  countryName,
  current,
  formatOf,
  genreOf,
  genres,
  placeName,
  samePlace,
  songOf,
  spotOf,
  total,
  whereOf,
  within,
  type Overview,
  type Station
} from './catalog';
import { setLanguagePreference } from '../i18n/locale.svelte';

const station = (tags: string, codec = 'AAC', bitrate = 128): Station => ({
  id: 'x',
  name: 'X',
  homepage: '',
  countrycode: 'US',
  place: 'Boston',
  tags,
  codec,
  bitrate,
  custom: false
});

// The language of the browser otherwise.
setLanguagePreference('it');

describe('the place chosen', () => {
  const roma = { continent: 'EU', countrycode: 'IT', place: 'Roma', stations: 117 };

  it('is the country when the place has no name', () => {
    expect(spotOf(roma)).toEqual({ continent: 'EU', country: 'IT', place: roma });
    expect(spotOf({ ...roma, place: null })).toEqual({ continent: 'EU', country: 'IT' });
  });

  const overview: Overview = {
    stations: 1500,
    countries: 2,
    continents: [
      {
        code: 'EU',
        stations: 364,
        countries: [
          { countrycode: 'IT', stations: 363 },
          { countrycode: 'NL', stations: 1 }
        ]
      }
    ]
  };

  it('follows an update of the catalog, up a level when it is gone', () => {
    const now = { ...roma, stations: 120 };
    expect(current(overview, spotOf(roma), now)).toEqual(spotOf(now));
    expect(current(overview, spotOf(roma))).toEqual({ continent: 'EU', country: 'IT' });
    expect(current(overview, { continent: 'EU', country: 'FR' })).toEqual({ continent: 'EU' });
    expect(current(overview, { continent: 'AN', country: 'AQ' })).toEqual({});
    expect(current(overview, { continent: 'EU' })).toEqual({ continent: 'EU' });
  });

  it('counts all the stations of its level', () => {
    expect(total(overview, {})).toBe('1.500 stazioni nel mondo');
    expect(total(overview, { continent: 'EU' })).toBe('364 stazioni in Europa');
    expect(total(overview, { continent: 'EU', country: 'IT' })).toBe('363 stazioni in Italia');
    expect(total(overview, { continent: 'EU', country: 'NL' })).toBe('1 stazione nei Paesi Bassi');
    expect(total(overview, spotOf(roma))).toBe('117 stazioni in questo luogo');
  });

  it('writes the country with its article', () => {
    const after = (codes: string) => codes.split(' ').map((code) => within(countryName(code)));
    expect(after('IT US NL BQ PS GB IO DO IM KY AS FJ CU SH GI BM DJ KI RE WS AW')).toEqual([
      'in Italia',
      'negli Stati Uniti',
      'nei Paesi Bassi',
      'nei Caraibi Olandesi',
      'nei Territori Palestinesi',
      'nel Regno Unito',
      'nel Territorio Britannico dell’Oceano Indiano',
      'nella Repubblica Dominicana',
      'nell’Isola di Man',
      'nelle Isole Cayman',
      'nelle Samoa Americane',
      'nelle Figi',
      'a Cuba',
      'a Sant’Elena',
      'a Gibilterra',
      'a Bermuda',
      'a Gibuti',
      'a Kiribati',
      'a Riunione',
      'a Samoa',
      'ad Aruba'
    ]);
    setLanguagePreference('en');
    expect(after('IT US NL BQ PS IO DO IM KY GS')).toEqual([
      'in Italy',
      'in the United States',
      'in the Netherlands',
      'in the Caribbean Netherlands',
      'in the Palestinian Territories',
      'in the British Indian Ocean Territory',
      'in the Dominican Republic',
      'in the Isle of Man',
      'in the Cayman Islands',
      'in South Georgia & South Sandwich Islands'
    ]);
    setLanguagePreference('it');
  });
});

describe('the stations of the radio', () => {
  it('writes the place with its country', () => {
    expect(placeName({ countrycode: 'US', place: 'Boston' })).toBe('Boston, Stati Uniti');
    expect(placeName({ countrycode: 'IT', place: null })).toBe('Italia');
    expect(placeName({ countrycode: '', place: null })).toBe('');
  });

  it('writes where a station is', () => {
    const at = (place: string | null, countrycode: string) =>
      whereOf({ ...station(''), place, countrycode });
    expect(at('Lazio', 'IT')).toBe('Lazio · Italia');
    expect(at(null, 'IT')).toBe('Italia');
    expect(at(null, '')).toBe('');
  });

  it('tells the artist from the track on air', () => {
    expect(songOf('Nina Simone - Feeling Good')).toEqual({
      artist: 'Nina Simone',
      track: 'Feeling Good'
    });
    expect(songOf('A - B - C')).toEqual({ artist: 'A', track: 'B - C' });
    expect(songOf('Morning show')).toEqual({ artist: '', track: 'Morning show' });
    expect(songOf(' - Song')).toEqual({ artist: '', track: ' - Song' });
  });

  it('takes the first tag as the genre', () => {
    expect(genreOf(station('jazz,blues'))).toBe('Jazz');
    expect(genreOf(station(''))).toBe('');
  });

  it('writes the codec and the bitrate', () => {
    expect(formatOf(station(''))).toBe('AAC 128 kbps');
    expect(formatOf(station('', 'MP3', 0))).toBe('MP3');
  });

  it('lists the most common genres first', () => {
    const list = ['rock', 'jazz', 'rock', '', 'talk,news'].map((t) => station(t));
    expect(genres(list)).toEqual(['Rock', 'Jazz', 'Talk']);
    expect(genres(list, 1)).toEqual(['Rock']);
  });

  it('tells the same place', () => {
    const boston = { continent: 'NA', countrycode: 'US', place: 'Boston', stations: 1 };
    expect(samePlace(boston, { ...boston, stations: 3 })).toBe(true);
    expect(samePlace(boston, { ...boston, place: null })).toBe(false);
    expect(samePlace(boston, undefined)).toBe(false);
  });
});
