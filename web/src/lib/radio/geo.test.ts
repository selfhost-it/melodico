import { describe, expect, it } from 'vitest';
import {
  HEIGHT,
  MAX_ZOOM,
  WIDTH,
  WORLD,
  borders,
  clamp,
  frame,
  land,
  place,
  project,
  zoom
} from './geo';

describe('the map of the radio', () => {
  it('draws the land and the borders', () => {
    expect(land.startsWith('M')).toBe(true);
    expect(borders.startsWith('M')).toBe(true);
  });

  it('projects a city inside the box, Europe north of Africa', () => {
    const rome = project(12.5, 41.9)!;
    const lagos = project(3.4, 6.5)!;
    expect(rome[0]).toBeGreaterThan(0);
    expect(rome[0]).toBeLessThan(WIDTH);
    expect(rome[1]).toBeLessThan(lagos[1]);
  });

  it('keeps the view inside the drawing', () => {
    expect(clamp({ k: 0.5, x: 10, y: 10 })).toEqual(WORLD);
    expect(clamp({ k: 2, x: -5000, y: 50 })).toEqual({ k: 2, x: -WIDTH, y: 0 });
    expect(clamp({ k: 99, x: 0, y: 0 }).k).toBe(MAX_ZOOM);
  });

  it('frames points in the middle of the box', () => {
    expect(frame([])).toEqual(WORLD);
    const view = frame([
      [400, 200],
      [440, 220]
    ]);
    expect(view.k).toBeGreaterThan(1);
    const middle = place([420, 210], view)!;
    expect(middle.left).toBeCloseTo(50);
    expect(middle.top).toBeCloseTo(50);
  });

  it('zooms around a point, which stays where it is', () => {
    const view = zoom(WORLD, 2, 300, 200);
    expect(view.k).toBe(2);
    expect(place([300, 200], view)).toEqual(place([300, 200], WORLD));
    expect(zoom(view, 0.1)).toEqual(WORLD);
  });

  it('shows no point out of the view', () => {
    expect(place([WIDTH / 2, HEIGHT / 2], WORLD)).toEqual({ left: 50, top: 50 });
    expect(place([10, 10], { k: 4, x: -2000, y: -900 })).toBeNull();
  });
});
