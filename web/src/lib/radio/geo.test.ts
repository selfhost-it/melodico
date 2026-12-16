import { describe, expect, it } from 'vitest';
import {
  HEIGHT,
  WIDTH,
  WORLD,
  borders,
  centre,
  clamp,
  closest,
  degree,
  focus,
  frame,
  land,
  pan,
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
  });

  it('comes as close on a small map as on a large one', () => {
    const [rome, north] = [project(12.5, 41.9)!, project(12.5, 42.9)!];
    expect(degree(10, WIDTH)).toBeCloseTo((rome[1] - north[1]) * 10, -1);
    expect(degree(closest(1400), 1400)).toBeCloseTo(240);
    expect(degree(closest(356), 356)).toBeCloseTo(240);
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

  it('frames at the least zoom asked, the point in the middle', () => {
    const one = frame([[500, 235]], 60, 6);
    expect(one.k).toBe(6);
    const middle = place([500, 235], one)!;
    expect([middle.left, middle.top].map(Math.round)).toEqual([50, 50]);
    expect(centre([0, 0], 4)).toEqual({ k: 4, x: 0, y: 0 });
  });

  it('frames each step of the path, never farther than the continent', () => {
    const [milano, roma, paris, oslo, madrid] = [
      project(9.2, 45.5)!,
      project(12.5, 41.9)!,
      project(2.3, 48.9)!,
      project(10.7, 59.9)!,
      project(-3.7, 40.4)!
    ];
    const europe = [milano, roma, paris, oslo, madrid];
    expect(focus([])).toEqual(WORLD);
    const continent = focus(europe);
    expect(continent.k).toBeGreaterThan(1);
    // Italy fills the map: its cities far apart, both in view.
    const italy = focus(europe, { country: [milano, roma] });
    expect(italy.k).toBeGreaterThan(continent.k * 2);
    const [m, r] = [place(milano, italy)!, place(roma, italy)!];
    expect(r.top - m.top).toBeGreaterThan(10);
    // A city keeps the zoom, or the continent's when that is closer.
    expect(focus(europe, { city: paris, k: 1 }).k).toBe(continent.k);
    const city = focus(europe, { city: paris, k: 9 });
    expect(city.k).toBe(9);
    const middle = place(paris, city)!;
    expect([middle.left, middle.top].map(Math.round)).toEqual([50, 50]);
  });

  it('zooms around a point, which stays where it is', () => {
    const view = zoom(WORLD, 2, 300, 200);
    expect(view.k).toBe(2);
    expect(place([300, 200], view)).toEqual(place([300, 200], WORLD));
    expect(zoom(view, 0.1)).toEqual(WORLD);
  });

  it('moves by a third of the view, up to the edge of the drawing', () => {
    expect(pan(WORLD, 1, 0)).toEqual(WORLD);
    const right = pan({ k: 2, x: 0, y: 0 }, 1, 0);
    expect(right.x).toBeCloseTo(-WIDTH / 3);
    expect(right.y).toBe(0);
    expect(pan(right, -1, 0)).toEqual({ k: 2, x: 0, y: 0 });
    expect(pan({ k: 2, x: 0, y: 0 }, -1, -1)).toEqual({ k: 2, x: 0, y: 0 });
    expect(pan({ k: 2, x: -900, y: -400 }, 1, 1)).toEqual({ k: 2, x: -WIDTH, y: -HEIGHT });
  });

  it('shows no point out of the view', () => {
    expect(place([WIDTH / 2, HEIGHT / 2], WORLD)).toEqual({ left: 50, top: 50 });
    expect(place([10, 10], { k: 4, x: -2000, y: -900 })).toBeNull();
    // A map wider than the drawing shows the points past its sides, not those above or below.
    const beside = { k: 2, x: -100, y: 0 };
    expect(place([0, 100], beside)).toBeNull();
    expect(place([0, 100], beside, 10)!.left).toBeCloseTo(-10);
    expect(place([600, 0], { k: 2, x: -100, y: -10 }, 50)).toBeNull();
  });
});
