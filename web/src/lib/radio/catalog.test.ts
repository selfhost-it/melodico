import { describe, expect, it } from 'vitest';
import { formatOf, genreOf, genres, placeName, samePlace, type Station } from './catalog';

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

describe('the stations of the radio', () => {
  it('writes the place with its country', () => {
    expect(placeName({ countrycode: 'US', place: 'Boston' })).toBe('Boston, Stati Uniti');
    expect(placeName({ countrycode: 'IT', place: null })).toBe('Italia');
    expect(placeName({ countrycode: '', place: null })).toBe('');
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
