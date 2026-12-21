import { describe, expect, it } from 'vitest';
import { madeUpCover, wallLayout } from './covers';

describe('the cover wall', () => {
  it.each([
    [390, 844],
    [600, 1024],
    [820, 1180],
    [1080, 1920],
    [1440, 900],
    [2560, 1440],
    [3840, 2160]
  ])('covers %i × %i with whole rows', (width, height) => {
    const phone = width <= 600;
    const { wallHeight, columns, count, gap, insetX, insetY } = wallLayout(width, height, phone);
    const across = width + 2 * insetX;
    const coverSize = (across - gap * (columns - 1)) / columns;
    const gridHeight = (count / columns) * (coverSize + gap) - gap;

    expect(wallHeight).toBe(phone ? 200 : height);
    if (phone) expect(columns).toBe(5);
    expect(count % columns).toBe(0);
    expect(gridHeight).toBeGreaterThanOrEqual(wallHeight + 2 * insetY + 120 - 0.001);
  });

  // The wide viewport needs more top overflow. The tall one needs more side overflow.
  it.each([
    [3840, 2160, 152, 277],
    [1080, 1920, 140, 80]
  ])('allows for the tilt at %i × %i', (width, height, insetX, insetY) => {
    expect(wallLayout(width, height, false)).toMatchObject({ insetX, insetY });
  });

  it('fills more rows when a desktop viewport gets taller', () => {
    expect(wallLayout(1440, 1920, false).count).toBeGreaterThan(wallLayout(1440, 900, false).count);
  });

  it('uses the background color for the hole in the ring', () => {
    const { bg, first, second } = madeUpCover(0, 4);
    expect(first).toContain('background:#F2C14E');
    expect(second).toContain(`background:${bg}`);
  });
});
