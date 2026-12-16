import type { Locator } from '@playwright/test';
import { newUser } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { COUNTRIES, catalog, chosen, europe, overlaps, spotOf } from './radio';

// The map of the radio page on the catalog of tests/radio.sql: six stations in Italy,
// France, the United States and Brazil. Each test has a user of its own: "never heard" is per user.
// The bar under the map has its own tests (radio-bar.spec.ts).
test.use({ locale: 'it-IT' });

test('the map leads from a continent to a country, a place and its stations', async ({
  page,
  browserName
}) => {
  await newUser(page, `radio-map-${browserName}`);
  await catalog(page);
  await page.goto('/radio');
  await expect(page.getByRole('heading', { level: 1, name: 'Radio' })).toBeVisible();
  await expect(page.getByText('6 stazioni web in 4 paesi.')).toBeVisible();
  const map = page.getByRole('region', { name: 'Mappa delle radio' });
  const world = page.getByRole('region', { name: '6 stazioni nel mondo' });
  await expect(world.getByRole('listitem')).toHaveCount(6);
  await expect(world).toContainText('6 stazioni che non hai mai ascoltato');
  await expect(map.getByText('Scegli un continente')).toBeVisible();
  await chosen(page, ['Tutti i continenti']);
  await checkA11y(page);

  await map.getByRole('button', { name: 'Europa: 4 stazioni. Apri' }).click();
  await chosen(page, ['Europa', 'Tutti i paesi']);
  await expect(map.getByText('Scegli un paese')).toBeVisible();
  await expect(
    page.getByRole('region', { name: '4 stazioni in Europa' }).getByRole('listitem')
  ).toHaveCount(4);
  await expect(map.getByRole('button', { name: 'Francia: 1 stazione. Apri' })).toBeVisible();
  await map.getByRole('button', { name: 'Italia: 3 stazioni. Apri' }).click();
  await chosen(page, ['Europa', 'Italia', 'Tutti i luoghi']);
  await expect(map.getByText('Scegli un luogo')).toBeVisible();
  const italy = page.getByRole('region', { name: '3 stazioni in Italia' });
  await expect(italy.getByRole('listitem')).toHaveCount(3);
  await map.getByRole('button', { name: 'Roma: 2 stazioni' }).click();
  await chosen(page, ['Europa', 'Italia', 'Roma']);
  await expect(map.getByText('2 stazioni in questo luogo')).toBeVisible();
  const roma = page.getByRole('region', { name: '2 stazioni in questo luogo' });
  await expect(roma.getByRole('listitem')).toHaveCount(2);
  await expect(roma).toContainText('Roma · Jazz · MP3 128 kbps');
  await checkA11y(page);

  // The genres of the stations shown, "Tutti" first; the line above counts what they leave.
  const genres = roma.getByRole('group', { name: 'Filtra per genere' });
  await genres.getByRole('button', { name: 'Rock' }).click();
  await expect(roma.getByRole('listitem')).toHaveCount(1);
  await expect(roma).toContainText('Tevere Rock');
  await expect(roma).toContainText('1 stazione che non hai mai ascoltato');
  await genres.getByRole('button', { name: 'Tutti' }).click();
  await expect(roma.getByRole('listitem')).toHaveCount(2);

  // "Riduci lo zoom" goes up a level, the world button to the top.
  const zoomOut = map.getByRole('button', { name: 'Riduci lo zoom' });
  await zoomOut.click();
  await expect(italy.getByRole('listitem')).toHaveCount(3);
  await chosen(page, ['Europa', 'Italia', 'Tutti i luoghi']);
  await map.getByRole('button', { name: 'Torna alla vista del mondo' }).click();
  await expect(world.getByRole('listitem')).toHaveCount(6);
  await chosen(page, ['Tutti i continenti']);
  await expect(zoomOut).toBeDisabled();

  // The buttons zoom the world in and out, too.
  await map.getByRole('button', { name: 'Ingrandisci la mappa' }).click();
  await expect(zoomOut).toBeEnabled();
  await zoomOut.click();
  await expect(zoomOut).toBeDisabled();
});

/** Zooms in until the marker `to` shows; `from`, at the same point, stays. */
async function closer(map: Locator, from: string, to: string): Promise<void> {
  const place = map.getByRole('button', { name: to });
  await expect(place).toBeHidden();
  await expect(async () => {
    await map.getByRole('button', { name: 'Ingrandisci la mappa' }).click();
    await expect(place).toBeVisible({ timeout: 200 });
  }).toPass({ intervals: [50] });
  await expect(map.getByRole('button', { name: from })).toBeVisible();
  expect(await overlaps(map)).toEqual([]);
}

/** Whether the marker of the Netherlands is back at `at`. */
async function near(map: Locator, at: [number, number]): Promise<boolean> {
  const [x, y] = await spotOf(map, 'Paesi Bassi: 677 stazioni');
  return Math.abs(x - at[0]) < 0.1 && Math.abs(y - at[1]) < 0.1;
}

test('the labels never cover one another, and the levels lead the zoom', async ({
  page,
  browserName
}) => {
  const map = await europe(page, `radio-dense-${browserName}`);
  expect(await overlaps(map)).toEqual([]);
  const markers = map.locator('.marker');
  expect(await markers.count()).toBeLessThan(COUNTRIES.length);

  // "Riduci lo zoom" goes back to the whole continent before it goes up a level.
  const before = await spotOf(map, 'Paesi Bassi: 677 stazioni');
  const zoomIn = map.getByRole('button', { name: 'Ingrandisci la mappa' });
  const zoomOut = map.getByRole('button', { name: 'Riduci lo zoom' });
  await zoomIn.click();
  await zoomIn.click();
  await expect.poll(() => near(map, before)).toBe(false);
  expect(await overlaps(map)).toEqual([]);
  await zoomOut.click();
  await zoomOut.click();
  await expect.poll(() => near(map, before)).toBe(true);
  await chosen(page, ['Europa', 'Tutti i paesi']);

  // A country frames its places: Milano and Roma, far apart in it, stand on both sides of the middle.
  await map.getByRole('button', { name: 'Italia: 617 stazioni' }).click();
  await chosen(page, ['Europa', 'Italia', 'Tutti i luoghi']);
  await expect(map.getByRole('button', { name: 'Milano: 142 stazioni' })).toBeVisible();
  const [milano, roma] = [
    await spotOf(map, 'Milano: 142 stazioni'),
    await spotOf(map, 'Roma: 117 stazioni')
  ];
  expect(roma[1] - milano[1]).toBeGreaterThan(25);
  expect(await overlaps(map)).toEqual([]);

  // At the view of a level it goes up, one level at a time.
  await zoomOut.click();
  await chosen(page, ['Europa', 'Tutti i paesi']);
  await expect.poll(() => near(map, before)).toBe(true);
  await zoomOut.click();
  await chosen(page, ['Tutti i continenti']);
  await expect(map.getByRole('button', { name: 'Europa: 3.152 stazioni. Apri' })).toBeVisible();
  await expect(zoomOut).toBeDisabled();
});

test('a closer zoom shows the place under the label of another', async ({ page, browserName }) => {
  const map = await europe(page, `radio-city-${browserName}`);
  await map.getByRole('button', { name: 'Italia: 617 stazioni' }).click();
  await closer(map, 'Roma: 117 stazioni', 'Lazio: 90 stazioni');
  await map.getByRole('button', { name: 'Lazio: 90 stazioni' }).click();
  await chosen(page, ['Europa', 'Italia', 'Lazio']);
});

test.describe('on a phone', () => {
  test.use({ viewport: { width: 390, height: 844 } });

  test('the labels stay apart, a tap frames a country, the button goes up', async ({
    page,
    browserName
  }) => {
    const map = await europe(page, `radio-phone-${browserName}`);
    expect(await overlaps(map)).toEqual([]);
    await map.getByRole('button', { name: 'Paesi Bassi: 677 stazioni' }).click();
    await chosen(page, ['Europa', 'Paesi Bassi', 'Tutti i luoghi']);
    await expect(map.getByRole('button', { name: 'Noord-Holland: 204 stazioni' })).toBeVisible();
    expect(await overlaps(map)).toEqual([]);
    await map.getByRole('button', { name: 'Riduci lo zoom' }).click();
    await chosen(page, ['Europa', 'Tutti i paesi']);
    await map.getByRole('button', { name: 'Paesi Bassi: 677 stazioni' }).click();
    await closer(map, 'Noord-Holland: 204 stazioni', 'Amsterdam: 104 stazioni');
    await checkA11y(page);
  });

  test('a wide country shows the labels at its sides whole', async ({ page, browserName }) => {
    await newUser(page, `radio-wide-${browserName}`);
    await catalog(page);
    const at = (countrycode: string, lat: number, long: number, stations: number) => ({
      countrycode,
      lat,
      long,
      stations
    });
    const countries = [at('AU', -33.9, 151.2, 860), at('NZ', -36.8, 174.8, 90)];
    await page.route('**/api/radio/overview', (route) =>
      route.fulfill({
        json: {
          stations: 950,
          countries: 2,
          continents: [{ code: 'OC', stations: 950, countries }]
        }
      })
    );
    await page.route(/\/api\/radio\/places\?country=AU/, (route) =>
      route.fulfill({
        json: [
          { place: 'Western Australia', ...at('AU', -31.9, 115.9, 310) },
          { place: 'Queensland', ...at('AU', -27.5, 153, 180) },
          { place: 'Victoria', ...at('AU', -37.8, 145, 120) }
        ].map((p) => ({ continent: 'OC', ...p }))
      })
    );
    await page.goto('/radio?country=AU');
    const map = page.getByRole('region', { name: 'Mappa delle radio' });
    const view = (await map.locator('.view').boundingBox())!;
    for (const name of ['Western Australia: 310 stazioni', 'Queensland: 180 stazioni']) {
      const { x, width } = (await map.getByRole('button', { name }).boundingBox())!;
      expect(x).toBeGreaterThanOrEqual(view.x);
      expect(x + width).toBeLessThanOrEqual(view.x + view.width);
    }
  });

  test('the labels of the continents stay apart', async ({ page, browserName }) => {
    await newUser(page, `radio-world-${browserName}`);
    await catalog(page);
    const counts = { EU: 21345, NA: 11234, AS: 7123, SA: 5432, OC: 1987, AF: 987 };
    await page.route('**/api/radio/overview', (route) =>
      route.fulfill({
        json: {
          stations: 48108,
          countries: 6,
          continents: Object.entries(counts).map(([code, stations]) => ({
            code,
            stations,
            countries: []
          }))
        }
      })
    );
    await page.goto('/radio');
    const map = page.getByRole('region', { name: 'Mappa delle radio' });
    await expect(map.getByRole('button', { name: /^Europa/ })).toBeVisible();
    expect(await overlaps(map)).toEqual([]);
  });
});
