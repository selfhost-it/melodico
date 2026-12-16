import { geoNaturalEarth1, geoPath, type ExtendedFeatureCollection } from 'd3-geo';
import { feature, mesh } from 'topojson-client';
import atlas from 'world-atlas/countries-110m.json';

/** The map of the radio is drawn in a box of this size. */
export const WIDTH = 1000;
export const HEIGHT = 470;
/** Where the map is: a point `p` of the drawing shows at `p * k + (x, y)`. */
export type View = { k: number; x: number; y: number };
export const WORLD: View = { k: 1, x: 0, y: 0 };

const topology = atlas as unknown as Parameters<typeof mesh>[0];
const shapes = topology.objects.countries as NonNullable<Parameters<typeof mesh>[1]>;
const countries = feature(topology, shapes) as unknown as ExtendedFeatureCollection;
// Antarctica holds no city: the map leaves it out, as the design does.
const inhabited = {
  ...countries,
  features: countries.features.filter((f) => f.properties?.name !== 'Antarctica')
};
const projection = geoNaturalEarth1().fitSize([WIDTH, HEIGHT], inhabited);
const path = geoPath(projection);

/** The land, and the borders between countries: the paths of the SVG. */
export const land = path(inhabited) ?? '';
export const borders = path(mesh(topology, shapes, (a, b) => a !== b)) ?? '';

/** Where longitude and latitude fall on the drawing; null for a point the projection cannot show. */
export function project(long: number, lat: number): [number, number] | null {
  return projection([long, lat]);
}

const DEGREE = project(0, 0)![1] - project(0, 1)![1];
/** About the px of a degree of latitude at zoom `k`, on a map `width` px wide. */
export function degree(k: number, width: number): number {
  return (DEGREE * k * width) / WIDTH;
}

/**
 * The closest zoom of a map `width` px wide: 240 px a degree. Labels keep their size on any screen,
 * so a small map needs a closer zoom to take the same places apart.
 */
export function closest(width: number): number {
  return 240 / degree(1, width);
}

/** Where the label of each continent goes (longitude, latitude), as in the design. */
export const CONTINENTS: Record<string, [number, number]> = {
  NA: [-100, 45],
  SA: [-60, -15],
  EU: [15, 52],
  AF: [20, 5],
  AS: [95, 38],
  OC: [140, -26],
  AN: [0, -75]
};

/** `view` kept inside the drawing: the zoom 1 or closer, no empty border. */
export function clamp(view: View): View {
  const k = Math.max(view.k, 1);
  const x = Math.min(Math.max(view.x, WIDTH - WIDTH * k), 0);
  const y = Math.min(Math.max(view.y, HEIGHT - HEIGHT * k), 0);
  return { k, x, y };
}

/** The view at zoom `k` with the point `p` of the drawing in the middle, as far as the drawing goes. */
export function centre(p: [number, number], k: number): View {
  return clamp({ k, x: WIDTH / 2 - k * p[0], y: HEIGHT / 2 - k * p[1] });
}

/** A point of the drawing to frame, and the room its label takes on each side (`room`). */
export type Framed = [x: number, y: number, room?: number];

/**
 * The room a label `px` wide takes on each side of its point, with a gap to the edge, in units of the
 * box of a map `width` px wide. At most a third of the box: a very long name leaves space to the places.
 */
export function room(px: number, width: number): number {
  return Math.min(((px / 2 + 8) * WIDTH) / width, WIDTH / 3);
}

/**
 * The view that frames `points` of the drawing, with a margin and with room for their labels, at the
 * zoom `least` or closer; the world when there are none.
 */
export function frame(points: Framed[], margin = 60, least = 1): View {
  if (!points.length) return WORLD;
  const xs = points.map((p) => p[0]);
  const ys = points.map((p) => p[1]);
  const [x0, x1, y0, y1] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
  let k = Math.min(WIDTH / (x1 - x0 + 2 * margin), HEIGHT / (y1 - y0 + 2 * margin));
  // Labels keep their size at any zoom: each two points leave room for theirs beside them.
  for (const [a, , left = 0] of points)
    for (const [b, , right = 0] of points)
      if (b > a) k = Math.min(k, (WIDTH - left - right) / (b - a));
  k = Math.max(k, least);
  const from = Math.min(...points.map(([x, , side = 0]) => x - side / k));
  const to = Math.max(...points.map(([x, , side = 0]) => x + side / k));
  return centre([(from + to) / 2, (y0 + y1) / 2], k);
}

/**
 * The view of the spot chosen: a continent frames its `countries` (none for the world), a country
 * its `places`, never farther than the continent. A `city` comes to the middle at the zoom `k` or
 * the country's, whichever is closer, as choosing a city keeps the scale.
 */
export function focus(
  countries: [number, number][],
  places: Framed[] = [],
  city?: [number, number],
  k = 1
): View {
  const whole = frame(countries);
  const near = places.length ? frame(places, 12, whole.k) : whole;
  return city ? centre(city, Math.max(k, near.k)) : near;
}

/** `view` zoomed by `factor` around the point (`cx`, `cy`) of the box. */
export function zoom(view: View, factor: number, cx = WIDTH / 2, cy = HEIGHT / 2): View {
  const k = Math.max(view.k * factor, 1);
  const f = k / view.k;
  return clamp({ k, x: cx - (cx - view.x) * f, y: cy - (cy - view.y) * f });
}

/** `view` moved by a third of the box, right and down for positive numbers, up to the edge of the drawing. */
export function pan(view: View, right: number, down: number): View {
  return clamp({ ...view, x: view.x - (right * WIDTH) / 3, y: view.y - (down * HEIGHT) / 3 });
}

/**
 * Where the point `p` of the drawing shows in `view`, in percent of the box; null outside it, or
 * farther than `side` percent past its left or right edge, where a map wider than the drawing goes on.
 */
export function place(
  p: [number, number],
  view: View,
  side = 0
): { left: number; top: number } | null {
  const left = ((p[0] * view.k + view.x) / WIDTH) * 100;
  const top = ((p[1] * view.k + view.y) / HEIGHT) * 100;
  return left < -side || left > 100 + side || top < 0 || top > 100 ? null : { left, top };
}
