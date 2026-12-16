import { describe, expect, it } from 'vitest';
import {
  formatOf,
  genreOf,
  genres,
  placeName,
  samePlace,
  songOf,
  whereOf,
  type Station
} from './catalog';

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
