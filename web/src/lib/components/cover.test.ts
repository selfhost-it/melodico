import { describe, expect, it } from 'vitest';
import { coverColumns, coverSizes, placeholder } from './cover';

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

  it('fits as many covers of each size as the width allows', () => {
    expect(all(1400)).toEqual([8, 6, 5]);
    expect(all(1040)).toEqual([6, 5, 4]);
  });

  it('keeps the three sizes apart where few covers fit', () => {
    expect(all(788)).toEqual([5, 4, 3]);
    expect(all(314)).toEqual([3, 2, 1]);
  });
});
