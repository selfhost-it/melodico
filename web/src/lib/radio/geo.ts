import { geoNaturalEarth1, geoPath, type ExtendedFeatureCollection } from 'd3-geo';
import { feature, mesh } from 'topojson-client';
import atlas from 'world-atlas/countries-110m.json';

/** The map of the radio is drawn in a box of this size. */
export const WIDTH = 1000;
export const HEIGHT = 470;
/** The deepest zoom. */
export const MAX_ZOOM = 12;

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

/** `view` kept inside the drawing: the zoom between 1 and MAX_ZOOM, no empty border. */
export function clamp(view: View): View {
  const k = Math.min(Math.max(view.k, 1), MAX_ZOOM);
  const x = Math.min(Math.max(view.x, WIDTH - WIDTH * k), 0);
  const y = Math.min(Math.max(view.y, HEIGHT - HEIGHT * k), 0);
  return { k, x, y };
}

/** The view that frames `points` of the drawing, with a margin; the world when there are none. */
export function frame(points: [number, number][], margin = 60): View {
  if (!points.length) return WORLD;
  const xs = points.map((p) => p[0]);
  const ys = points.map((p) => p[1]);
  const [x0, x1, y0, y1] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
  const k = Math.min(WIDTH / (x1 - x0 + 2 * margin), HEIGHT / (y1 - y0 + 2 * margin));
  const kk = Math.min(Math.max(k, 1), MAX_ZOOM);
  return clamp({
    k: kk,
    x: WIDTH / 2 - kk * ((x0 + x1) / 2),
    y: HEIGHT / 2 - kk * ((y0 + y1) / 2)
  });
}

/** `view` zoomed by `factor` around the point (`cx`, `cy`) of the box. */
export function zoom(view: View, factor: number, cx = WIDTH / 2, cy = HEIGHT / 2): View {
  const k = Math.min(Math.max(view.k * factor, 1), MAX_ZOOM);
  const f = k / view.k;
  return clamp({ k, x: cx - (cx - view.x) * f, y: cy - (cy - view.y) * f });
}

/** Where the point `p` of the drawing shows in `view`, in percent of the box; null outside it. */
export function place(p: [number, number], view: View): { left: number; top: number } | null {
  const left = ((p[0] * view.k + view.x) / WIDTH) * 100;
  const top = ((p[1] * view.k + view.y) / HEIGHT) * 100;
  return left < 0 || left > 100 || top < 0 || top > 100 ? null : { left, top };
}
