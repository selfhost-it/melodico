import type { Locator, Route } from '@playwright/test';
import { newUser } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { EUROPE, catalog, europe, overlaps, spotOf } from './radio';

// The map of the radio page on the catalog of tests/radio.sql: six stations in Italy,
// France, the United States and Brazil. Each test has a user of its own: "never heard" is per user.
test.use({ locale: 'it-IT' });

test('the map leads from a continent to a city and its stations', async ({ page, browserName }) => {
  await newUser(page, `radio-map-${browserName}`);
  await catalog(page);
  await page.goto('/radio');
  await expect(page.getByRole('heading', { level: 1, name: 'Radio' })).toBeVisible();
  await expect(page.getByText('6 stazioni web in 4 paesi.')).toBeVisible();
  const map = page.getByRole('region', { name: 'Mappa delle radio' });
  const crumbs = page.getByRole('navigation', { name: 'Percorso sulla mappa' });
  const fresh = page.getByRole('region', { name: 'Nuove stazioni da scoprire' });
  await expect(fresh.getByRole('listitem')).toHaveCount(6);
  await expect(map.getByText('Scegli un continente')).toBeVisible();
  await checkA11y(page);

  await map.getByRole('button', { name: 'Europa: 4 stazioni. Apri' }).click();
  await expect(crumbs).toContainText('Europa');
  await expect(map.getByText('Scegli una città')).toBeVisible();
  await map.getByRole('button', { name: 'Roma: 2 stazioni' }).click();
  await expect(crumbs).toContainText('Roma, Italia');
  await expect(map.getByText('2 stazioni in questa città')).toBeVisible();
  const roma = page.getByRole('region', { name: 'Nuove stazioni a Roma' });
  await expect(roma.getByRole('listitem')).toHaveCount(2);
  await expect(roma).toContainText('Roma · Jazz · MP3 128 kbps');
  await checkA11y(page);

  // The genres of the stations shown, "Tutti" first.
  const genres = roma.getByRole('group', { name: 'Filtra per genere' });
  await genres.getByRole('button', { name: 'Rock' }).click();
  await expect(roma.getByRole('listitem')).toHaveCount(1);
  await expect(roma).toContainText('Tevere Rock');
  await genres.getByRole('button', { name: 'Tutti' }).click();
  await expect(roma.getByRole('listitem')).toHaveCount(2);

  // The path goes back a step, the button to the world.
  await crumbs.getByRole('button', { name: 'Europa' }).click();
  await expect(page.getByRole('region', { name: 'Nuove stazioni in Europa' })).toBeVisible();
  await map.getByRole('button', { name: 'Torna alla vista del mondo' }).click();
  await expect(fresh.getByRole('listitem')).toHaveCount(6);
  const zoomOut = map.getByRole('button', { name: 'Riduci lo zoom' });
  await expect(zoomOut).toBeDisabled();

  // The buttons zoom the world in and out, too.
  await map.getByRole('button', { name: 'Ingrandisci la mappa' }).click();
  await expect(zoomOut).toBeEnabled();
  await zoomOut.click();
  await expect(zoomOut).toBeDisabled();
});

test('the lists open the same places from the keyboard', async ({ page, browserName }) => {
  await newUser(page, `radio-list-${browserName}`);
  await catalog(page);
  await page.goto('/radio');
  await page.getByText('Sfoglia come elenco').click();
  const southAmerica = page.getByRole('button', { name: 'Sud America 1' });
  await southAmerica.focus();
  await page.keyboard.press('Enter');
  await expect(southAmerica).toHaveAttribute('aria-expanded', 'true');
  const places = page.getByRole('list', { name: 'Luoghi di Sud America' });
  await places.getByRole('button', { name: 'Rio De Janeiro, Brasile 1' }).focus();
  await page.keyboard.press('Enter');
  const rio = page.getByRole('region', { name: 'Nuove stazioni a Rio De Janeiro' });
  await expect(rio.getByRole('listitem')).toHaveCount(1);
  await expect(rio).toContainText('Samba Rio');
  await checkA11y(page);
});

test('the link to a place opens it also on a fresh page', async ({ page, browserName }) => {
  await newUser(page, `radio-fresh-${browserName}`);
  await catalog(page);
  await page.goto('/radio?country=IT&place=Roma');
  await expect(page.getByRole('navigation', { name: 'Percorso sulla mappa' })).toContainText(
    'Roma, Italia'
  );
  await expect(page.getByRole('region', { name: 'Mappa delle radio' })).toBeInViewport();
});

test('a slow answer for the place of a link gives way to a newer choice', async ({
  page,
  browserName
}) => {
  await newUser(page, `radio-link-${browserName}`);
  await catalog(page);
  const held: Route[] = [];
  await page.route(
    (url) => url.pathname === '/api/radio/places' && url.searchParams.has('country'),
    (route) => void held.push(route)
  );
  const here = page
    .getByRole('navigation', { name: 'Percorso sulla mappa' })
    .locator('[aria-current]');
  /** Lets the lookup `i` answer, and the page draw what it does with it. */
  const answer = async (i: number) => {
    const answered = page.waitForResponse(/\/api\/radio\/places\?country=/);
    await held[i].continue();
    await (await answered).finished();
    await page.waitForTimeout(300);
  };

  // A continent chosen on the map while the link waits for its place.
  await page.goto('/radio?country=IT&place=Roma');
  await expect.poll(() => held.length).toBe(1);
  await page.getByRole('button', { name: 'Europa: 4 stazioni. Apri' }).click();
  await answer(0);
  await expect(here).toHaveText('Europa');

  // The Radio page of the sidebar, opened while the link waits.
  await page.goto('/radio?country=IT&place=Roma');
  await expect.poll(() => held.length).toBe(2);
  await page
    .getByRole('navigation', { name: 'Navigazione principale' })
    .getByRole('link', { name: 'Radio' })
    .click();
  await expect(page).toHaveURL('/radio');
  await answer(1);
  await expect(here).toHaveText('Mondo');
});

/** Zooms in, the country `from` chosen, until the marker of its city `to` shows. */
async function closer(map: Locator, from: string, to: string): Promise<void> {
  const city = map.getByRole('button', { name: to });
  await expect(city).toBeHidden();
  await expect(async () => {
    await map.getByRole('button', { name: 'Ingrandisci la mappa' }).click();
    await expect(city).toBeVisible({ timeout: 200 });
  }).toPass({ intervals: [50] });
  await expect(map.getByRole('button', { name: from })).toBeVisible();
  expect(await overlaps(map)).toEqual([]);
}

/** How far apart the markers of the Netherlands and Italy are, in percent of the map. */
async function apart(map: Locator): Promise<number> {
  const [a, b] = [
    await spotOf(map, 'Paesi Bassi: 677 stazioni'),
    await spotOf(map, 'Italia: 300 stazioni')
  ];
  return Math.hypot(a[0] - b[0], a[1] - b[1]);
}

/** Whether the marker of the Netherlands is back at `at`. */
async function near(map: Locator, at: [number, number]): Promise<boolean> {
  const [x, y] = await spotOf(map, 'Paesi Bassi: 677 stazioni');
  return Math.abs(x - at[0]) < 0.1 && Math.abs(y - at[1]) < 0.1;
}

test('the labels of a continent never cover one another, and the path leads the zoom', async ({
  page,
  browserName
}) => {
  const map = await europe(page, `radio-dense-${browserName}`);
  const crumbs = page.getByRole('navigation', { name: 'Percorso sulla mappa' });
  const markers = map.locator('.marker');
  expect(await overlaps(map)).toEqual([]);
  expect(await markers.count()).toBeLessThan(EUROPE.length);
  await page.getByText('Sfoglia come elenco').click();
  await expect(
    page.getByRole('list', { name: 'Luoghi di Europa' }).getByRole('listitem')
  ).toHaveCount(EUROPE.length);
  await checkA11y(page);

  // "Riduci lo zoom" goes back to the whole continent before it goes up the path.
  const before = await spotOf(map, 'Paesi Bassi: 677 stazioni');
  const far = await apart(map);
  const zoomIn = map.getByRole('button', { name: 'Ingrandisci la mappa' });
  const zoomOut = map.getByRole('button', { name: 'Riduci lo zoom' });
  await zoomIn.click();
  await zoomIn.click();
  await expect.poll(() => near(map, before)).toBe(false);
  expect(await overlaps(map)).toEqual([]);
  await zoomOut.click();
  await zoomOut.click();
  await expect.poll(() => near(map, before)).toBe(true);
  await expect(crumbs.locator('[aria-current]')).toHaveText('Europa');

  // A country frames its places: the map comes more than twice as close.
  await map.getByRole('button', { name: 'Italia: 300 stazioni' }).click();
  await expect(crumbs.locator('[aria-current]')).toHaveText('Italia');
  await expect(map.getByRole('button', { name: 'Italia: 300 stazioni' })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  await expect(map.getByRole('button', { name: 'Milano: 142 stazioni' })).toBeVisible();
  await expect.poll(() => apart(map)).toBeGreaterThan(far * 2);
  expect(await overlaps(map)).toEqual([]);

  // At the view of a step it goes up the path, one step at a time.
  await zoomOut.click();
  await expect(crumbs.locator('[aria-current]')).toHaveText('Europa');
  await expect.poll(() => near(map, before)).toBe(true);
  await zoomOut.click();
  await expect(crumbs.locator('[aria-current]')).toHaveText('Mondo');
  await expect(map.getByRole('button', { name: 'Europa: 4 stazioni. Apri' })).toBeVisible();
  await expect(zoomOut).toBeDisabled();
});

test('a closer zoom shows the city under the label of its country', async ({
  page,
  browserName
}) => {
  const map = await europe(page, `radio-city-${browserName}`);
  await map.getByRole('button', { name: 'Italia: 300 stazioni' }).click();
  await closer(map, 'Italia: 300 stazioni', 'Roma: 117 stazioni');
  await map.getByRole('button', { name: 'Roma: 117 stazioni' }).click();
  const crumbs = page.getByRole('navigation', { name: 'Percorso sulla mappa' });
  await expect(crumbs.locator('[aria-current]')).toHaveText('Roma, Italia');
});

test.describe('on a phone', () => {
  test.use({ viewport: { width: 390, height: 844 } });

  test('the labels stay apart, a tap frames a country, the button goes up', async ({
    page,
    browserName
  }) => {
    const map = await europe(page, `radio-phone-${browserName}`);
    const crumbs = page.getByRole('navigation', { name: 'Percorso sulla mappa' });
    expect(await overlaps(map)).toEqual([]);
    await map.getByRole('button', { name: 'Paesi Bassi: 677 stazioni' }).click();
    await expect(crumbs.locator('[aria-current]')).toHaveText('Paesi Bassi');
    expect(await overlaps(map)).toEqual([]);
    await map.getByRole('button', { name: 'Riduci lo zoom' }).click();
    await expect(crumbs.locator('[aria-current]')).toHaveText('Europa');
    await map.getByRole('button', { name: 'Paesi Bassi: 677 stazioni' }).click();
    await closer(map, 'Paesi Bassi: 677 stazioni', 'Amsterdam: 104 stazioni');
    await checkA11y(page);
  });
});
