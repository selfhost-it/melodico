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

// A dense Europe, as a real catalog has it: cities near each other, the Netherlands and Italy alone
// in the cell of their main city.
export const EUROPE: [string, string | null, number, number, number][] = [
  ['NL', null, 52.25, 5, 677],
  ['GB', 'London', 51.5, -0.1, 318],
  ['DE', null, 51.1, 10.4, 400],
  ['IT', null, 41.9, 12.5, 300],
  ['FR', 'Paris', 48.86, 2.35, 254],
  ['DE', 'Berlin', 52.5, 13.4, 221],
  ['PT', null, 39.4, -8.2, 159],
  ['IT', 'Milano', 45.46, 9.19, 142],
  ['ES', 'Madrid', 40.4, -3.7, 136],
  ['IT', 'Roma', 41.9, 12.5, 117],
  ['NL', 'Amsterdam', 52.37, 4.9, 104],
  ['DE', 'Köln', 50.94, 6.96, 90],
  ['BE', 'Bruxelles', 50.85, 4.35, 80],
  ['DE', 'Hamburg', 53.55, 10, 70],
  ['NL', 'Rotterdam', 51.92, 4.48, 60],
  ['PT', 'Lisboa', 38.72, -9.14, 60],
  ['NO', 'Oslo', 59.9, 10.75, 58],
  ['DE', 'Düsseldorf', 51.23, 6.78, 50],
  ['NL', 'Den Haag', 52.08, 4.3, 40],
  ['NL', 'Utrecht', 52.09, 5.12, 35]
];

/** The radio page with Europe open on the places above. */
export async function europe(page: Page, name: string): Promise<Locator> {
  await newUser(page, name);
  await catalog(page);
  await page.route(
    (url) => url.pathname === '/api/radio/places' && url.searchParams.get('continent') === 'EU',
    (route) =>
      route.fulfill({
        json: EUROPE.map(([countrycode, place, lat, long, stations]) => ({
          continent: 'EU',
          countrycode,
          place,
          lat,
          long,
          stations
        }))
      })
  );
  await page.goto('/radio');
  const map = page.getByRole('region', { name: 'Mappa delle radio' });
  await map.getByRole('button', { name: 'Europa: 4 stazioni. Apri' }).click();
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
