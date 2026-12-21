import { describe, expect, it } from 'vitest';
import { bookSizes, coverColumns, coverSizes, palette, placeholder, tint } from './cover';
import { contrast, over, parseColor } from '../styles/contrast';

it('keeps light text readable on each stable tint', () => {
  expect(tint('Jazz')).toBe(tint('Jazz'));
  const colors = new Set(Array.from({ length: 100 }, (_, i) => tint(String(i))));
  expect(colors.size).toBe(6);
  for (const color of colors) {
    for (const a of [0.6, 0.7]) {
      const background = over({ ...parseColor(color), a }, parseColor('#15151b'));
      expect(contrast(parseColor('#c9c9d1'), background)).toBeGreaterThanOrEqual(4.5);
    }
  }
});

it('uses the same palette for the author portrait and the original cover gradient', () => {
  expect(palette('Neon Tide')).toEqual(['#2B193D', '#FF6F59']);
  expect(palette('Neon Tide')).toEqual(palette('Neon Tide'));
  expect(placeholder('Neon Tide')).toBe(
    'linear-gradient(135deg, #2B193D 0%, #2B193D 45%, #FF6F59 100%)'
  );
});

describe('placeholder', () => {
  it('is a gradient, the same every time for a seed', () => {
    expect(placeholder('Neon Tide')).toMatch(/^linear-gradient\(135deg, #[0-9A-F]{6} /);
    expect(placeholder('Neon Tide')).toBe(placeholder('Neon Tide'));
  });

  it('varies with the seed', () => {
    const seen = new Set(['a', 'b', 'c', 'd', 'e', 'f', 'g', 'h'].map(placeholder));
    expect(seen.size).toBeGreaterThan(1);
  });

  it('accepts an empty seed', () => {
    expect(placeholder('')).toMatch(/^linear-gradient/);
  });
});

describe('coverSizes', () => {
  it('are the three sizes of the Albums page', () => {
    expect(coverSizes).toEqual({ small: 148, medium: 188, large: 236 });
  });
});

describe('coverColumns', () => {
  const all = (width: number) =>
    (['small', 'medium', 'large'] as const).map((size) => coverColumns(width, size, 24));

  it('fits portrait covers and keeps their sizes distinct on small screens', () => {
    const books = (width: number) =>
      (['small', 'medium', 'large'] as const).map((size) =>
        coverColumns(width, size, 24, bookSizes)
      );
    expect(books(320)).toEqual([3, 2, 1]);
    expect(books(768)).toEqual([5, 4, 3]);
    expect(books(1440)).toEqual([8, 7, 5]);
  });

  it('fits as many covers of each size as the width allows', () => {
    expect(all(1400)).toEqual([8, 6, 5]);
    expect(all(1040)).toEqual([6, 5, 4]);
  });

  it('keeps the three sizes apart where few covers fit', () => {
    expect(all(788)).toEqual([5, 4, 3]);
    expect(all(314)).toEqual([3, 2, 1]);
  });
});
