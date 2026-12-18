import type { Locator, Page } from '@playwright/test';
import { newUser } from './accounts';
import { expect } from './fixtures';

/** A personal station of the signed-in admin on `url`, at the end of its favorites. */
export async function personalStation(page: Page, name: string, url: string): Promise<void> {
  const headers = { 'sec-fetch-site': 'same-origin' };
  const made = await page.request.post('/api/radio/custom-stations', {
    data: { name, url, homepage: '' },
    headers
  });
  expect(made.status()).toBe(201);
  const { id } = (await made.json()) as { id: string };
  const favorite = await page.request.put(`/api/radio/favorites/${id}`, { headers });
  expect(favorite.status()).toBe(204);
}

/** Waits for tests/server.sh to load the radio catalog of tests/radio.sql: six stations. */
export async function catalog(page: Page): Promise<void> {
  await expect(async () => {
    const answer = await page.request.get('/api/radio/overview');
    expect(((await answer.json()) as { stations: number }).stations).toBe(6);
  }).toPass();
}

/** The bar of the place chosen, above the map: one selector per level. */
export const bar = (page: Page) => page.getByRole('group', { name: 'Luogo scelto' });

/** Waits for the selectors of the bar to show `names`, from the continent down. */
export async function chosen(page: Page, names: string[]): Promise<void> {
  await expect(bar(page).getByRole('combobox')).toHaveText(
    names.map((name) => new RegExp(`${name}\\s*$`))
  );
}

// A dense Europe, as a real catalog has it: countries near each other, and places at one point.
export const COUNTRIES: [string, number, number, number][] = [
  ['NL', 52.25, 5, 677],
  ['DE', 51.1, 10.4, 621],
  ['IT', 41.9, 12.5, 617],
  ['GB', 51.5, -0.1, 318],
  ['FR', 48.86, 2.35, 254],
  ['PT', 39.4, -8.2, 159],
  ['ES', 40.4, -3.7, 136],
  ['CH', 47.4, 8.5, 90],
  ['BE', 50.85, 4.35, 80],
  ['AT', 48.2, 16.4, 70],
  ['CZ', 50.1, 14.4, 60],
  ['NO', 59.9, 10.75, 58],
  ['LU', 49.6, 6.1, 12]
];
const PLACES: Record<string, [string, number, number, number][]> = {
  NL: [
    ['Noord-Holland', 52.37, 4.9, 204],
    ['Amsterdam', 52.37, 4.9, 104],
    ['Rotterdam', 51.92, 4.48, 60],
    ['Den Haag', 52.08, 4.3, 40],
    ['Utrecht', 52.09, 5.12, 35]
  ],
  IT: [
    ['Milano', 45.46, 9.19, 142],
    ['Roma', 41.9, 12.5, 117],
    ['Lazio', 41.9, 12.5, 90]
  ]
};

/** The radio page with Europe open on the countries above. */
export async function europe(page: Page, name: string): Promise<Locator> {
  await newUser(page, name);
  await catalog(page);
  const countries = COUNTRIES.map(([countrycode, lat, long, stations]) => ({
    countrycode,
    lat,
    long,
    stations
  }));
  const stations = countries.reduce((sum, c) => sum + c.stations, 0);
  await page.route('**/api/radio/overview', (route) =>
    route.fulfill({
      json: {
        stations,
        countries: countries.length,
        continents: [{ code: 'EU', stations, countries }]
      }
    })
  );
  await page.route(/\/api\/radio\/places\?country=/, (route) => {
    const countrycode = new URL(route.request().url()).searchParams.get('country')!;
    const places = (PLACES[countrycode] ?? []).map(([place, lat, long, stations]) => ({
      continent: 'EU',
      countrycode,
      place,
      lat,
      long,
      stations
    }));
    return route.fulfill({ json: places });
  });
  await page.goto('/radio');
  const map = page.getByRole('region', { name: 'Mappa delle radio' });
  await map.getByRole('button', { name: 'Europa: 3.152 stazioni. Apri' }).click();
  await expect(map.getByRole('button', { name: 'Paesi Bassi: 677 stazioni' })).toBeVisible();
  return map;
}

/** The markers of the map that cover one another, by name. */
export function overlaps(map: Locator): Promise<string[]> {
  return map.locator('.marker').evaluateAll((markers) => {
    const boxes = markers.map((m) => [m.textContent?.trim(), m.getBoundingClientRect()] as const);
    return boxes.flatMap(([a, p], i) =>
      boxes
        .slice(i + 1)
        .filter(
          ([, q]) => p.left < q.right && q.left < p.right && p.top < q.bottom && q.top < p.bottom
        )
        .map(([b]) => `${a} / ${b}`)
    );
  });
}

/** Where the marker of `name` is, in percent of the map: the map grows with the page. */
export function spotOf(map: Locator, name: string): Promise<[number, number]> {
  return map
    .getByRole('button', { name })
    .evaluate((el) => [parseFloat(el.style.left), parseFloat(el.style.top)] as [number, number]);
}
