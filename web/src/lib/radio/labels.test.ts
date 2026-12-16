import { describe, expect, it } from 'vitest';
import { HEIGHT, WIDTH, centre, closest, degree, place, project } from './geo';
import { LABEL_HEIGHT, labelWidth, readable } from './labels';

const at = (x: number, y: number, stations: number, pinned = false) => ({
  x,
  y,
  width: 100,
  height: LABEL_HEIGHT,
  stations,
  pinned
});

describe('the labels of the map', () => {
  it('grow with their text', () => {
    expect(labelWidth('Roma', '12')).toBeLessThan(labelWidth('Rio De Janeiro', '1.234'));
  });

  it('count a wide character as two', () => {
    // 3 glyphs of 12 px, 2 digits of 7 px and 40 px of paddings, gap and border.
    expect(labelWidth('東京都', '12')).toBeGreaterThanOrEqual(90);
    expect(labelWidth('서울', '3')).toBe(labelWidth('Rome', '3'));
    expect(labelWidth('𠮷野', '1')).toBeGreaterThanOrEqual(2 * 12 + 7 + 40);
  });

  it('keep the label of the most stations where two cover each other', () => {
    const [small, big] = [at(100, 100, 3), at(150, 110, 9)];
    expect(readable([small, big])).toEqual([big]);
  });

  it('keep the labels apart, in their order', () => {
    const labels = [at(100, 100, 3), at(300, 100, 1), at(100, 200, 2)];
    expect(readable(labels)).toEqual(labels);
    // 100 px wide and 4 px apart: 104 px between centres is the least.
    expect(readable([at(0, 0, 2), at(103, 0, 1)])).toHaveLength(1);
    expect(readable([at(0, 0, 2), at(104, 0, 1)])).toHaveLength(2);
  });

  it('always show the place chosen, and hide what it covers', () => {
    const chosen = at(120, 100, 1, true);
    expect(readable([at(100, 100, 50), chosen, at(400, 100, 7)])).toEqual([
      chosen,
      at(400, 100, 7)
    ]);
  });

  it('stand above or below a label at the same point, only where there is slack', () => {
    const [country, city] = [at(100, 100, 50), at(100, 100, 9)];
    expect(readable([city, country])).toEqual([country]);
    expect(readable([city, country], LABEL_HEIGHT)).toEqual([country]);
    const [moved, still] = readable([city, country], 40);
    expect(still).toEqual(country);
    expect(100 - moved.y).toBeGreaterThanOrEqual(LABEL_HEIGHT + 4);
    expect(100 - moved.y).toBeLessThanOrEqual(40);
    // The place chosen stays at its point: the country makes room.
    const chosen = { ...city, pinned: true };
    expect(readable([chosen, country], 40)[0]).toEqual(chosen);
    expect(readable([chosen, country], 40)).toHaveLength(2);
  });

  it.each([1400, 356])('all show at the closest zoom of a map %i px wide', (width) => {
    // Countries alone in the cell of their main city, and cities near each other.
    const places: [string, number, number, number, boolean?][] = [
      ['Paesi Bassi', 52.25, 5, 677, true],
      ['Italia', 42, 12.2, 300, true],
      ['Roma', 42, 12.2, 117],
      ['Amsterdam', 52.37, 4.9, 104],
      ['Köln', 50.94, 6.96, 90],
      ['Rotterdam', 51.92, 4.48, 60],
      ['Düsseldorf', 51.23, 6.78, 50],
      ['Den Haag', 52.08, 4.3, 40],
      ['Utrecht', 52.09, 5.12, 35]
    ];
    const k = closest(width);
    for (const [name, lat, long] of places) {
      const view = centre(project(long, lat)!, k);
      const labels = places.flatMap(([n, y, x, stations, pinned]) => {
        const pos = place(project(x, y)!, view);
        if (!pos) return [];
        return {
          name: n,
          x: (pos.left / 100) * width,
          y: (pos.top / 100) * ((width * HEIGHT) / WIDTH),
          width: labelWidth(n, String(stations)),
          height: LABEL_HEIGHT,
          stations,
          pinned
        };
      });
      expect(readable(labels, degree(k, width) / 2).map((l) => l.name)).toContain(name);
    }
  });

  it('show no two labels that overlap, however many', () => {
    const labels = Array.from({ length: 200 }, (_, i) =>
      at((i * 37) % 600, (i * 53) % 300, i % 17)
    );
    for (const slack of [0, 120]) {
      const shown = readable(labels, slack);
      expect(shown.length).toBeGreaterThan(5);
      expect(shown.length).toBeLessThan(labels.length);
      for (const a of shown)
        for (const b of shown)
          if (a !== b)
            expect(Math.abs(a.x - b.x) >= a.width + 4 || Math.abs(a.y - b.y) >= a.height + 4).toBe(
              true
            );
    }
  });
});
