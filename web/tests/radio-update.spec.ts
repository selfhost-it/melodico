import type { Page, Route } from '@playwright/test';
import { newUser } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { catalog, chosen } from './radio';

// "Aggiorna ora" of the radio catalog, admin only, on the catalog of tests/radio.sql. The test
// server reaches no radio-browser (tests/server.sh): a real update fails at once; its progress comes
// from a fake stream of events. A stream that ends is opened again; Firefox reports the end.
test.use({ locale: 'it-IT', expectedErrors: [/api\/events/] });

const update = (page: Page) => page.getByRole('button', { name: 'Aggiorna ora' });
const progress = (page: Page) =>
  page.getByRole('progressbar', { name: 'Avanzamento dell’aggiornamento del catalogo' });

/** The live events of `page`: `body`, sent again each time the stream opens. */
const events = (page: Page, body: string) =>
  page.route('**/api/events', (route) =>
    route.fulfill({ status: 200, contentType: 'text/event-stream', body })
  );

/** An empty catalog, as on a new server. */
const empty = (page: Page) =>
  page.route('**/api/radio/overview', (route) =>
    route.fulfill({ json: { stations: 0, countries: 0, continents: [] } })
  );

test('a user sees no update of the catalog', async ({ page, browserName }) => {
  await newUser(page, `radio-update-user-${browserName}`);
  await catalog(page);
  await page.goto('/radio');
  await expect(page.getByText('6 stazioni web in 4 paesi.')).toBeVisible();
  await expect(update(page)).toHaveCount(0);
  await empty(page);
  await page.reload();
  await expect(page.getByRole('heading', { name: 'Nessuna stazione nel catalogo' })).toBeVisible();
  await expect(update(page)).toHaveCount(0);
  await checkA11y(page);
});

test('the admin follows the progress of an update', async ({ page, browserName }) => {
  await newUser(page, `radio-update-progress-${browserName}`, 'admin');
  await catalog(page);
  const running = { id: 99, kind: 'radio_catalog', percent: 40, counters: { stations: 20000 } };
  await events(page, `event: job.progress\ndata: ${JSON.stringify(running)}\n\n`);
  await page.goto('/radio');
  await expect(page.getByText('6 stazioni web in 4 paesi.')).toBeVisible();
  await expect(page.getByText('Aggiornamento del catalogo: 20.000 stazioni web')).toBeVisible();
  await expect(page.getByText('40%', { exact: true })).toBeVisible();
  await expect(progress(page)).toHaveAttribute('aria-valuenow', '40');
  // A second update cannot start while one runs; the stations stay meanwhile.
  await expect(update(page)).toBeDisabled();
  await expect(page.getByRole('region', { name: '6 stazioni nel mondo' })).toBeVisible();
  await checkA11y(page);
});

test('the admin updates an empty catalog from its empty state', async ({ page, browserName }) => {
  await newUser(page, `radio-update-empty-${browserName}`, 'admin');
  await empty(page);
  // No event: the update shows as running from the answer of the server on.
  await events(page, ': nothing\n\n');
  let started = 0;
  await page.route('**/api/admin/radio/catalog', (route) => {
    if (route.request().method() !== 'POST') return route.fulfill({ json: { running: null } });
    started++;
    return route.fulfill({ status: 202, json: { job_id: 98 } });
  });
  await page.goto('/radio');
  await expect(page.getByRole('heading', { name: 'Nessuna stazione nel catalogo' })).toBeVisible();
  await expect(update(page)).toHaveCount(1);
  await update(page).click();
  await expect(progress(page)).toHaveAttribute('aria-valuenow', '0');
  await expect(update(page)).toBeDisabled();
  expect(started).toBe(1);
  await checkA11y(page);
});

test('the admin opens Radio while an update runs', async ({ page, browserName }) => {
  await newUser(page, `radio-update-running-${browserName}`, 'admin');
  await catalog(page);
  // The weekly update, between two pages of radio-browser: no `job.progress` yet on this page.
  await events(page, ': nothing\n\n');
  const running = { id: 97, percent: 30, counters: { stations: 15000 } };
  await page.route('**/api/admin/radio/catalog', (route) =>
    route.request().method() === 'GET' ? route.fulfill({ json: { running } }) : route.abort()
  );
  await page.goto('/radio');
  await expect(page.getByText('Aggiornamento del catalogo: 15.000 stazioni web')).toBeVisible();
  await expect(progress(page)).toHaveAttribute('aria-valuenow', '30');
  await expect(update(page)).toBeDisabled();
  await checkA11y(page);
});

test('the place chosen follows a new catalog', async ({ page, browserName }) => {
  await newUser(page, `radio-update-place-${browserName}`);
  await catalog(page);
  const streams: Route[] = [];
  await page.route('**/api/events', (route) => void streams.push(route));
  /** The stations of Roma, and whether it is among the places of Italy with the most. */
  let [roma, listed] = [2, true];
  await page.route(/\/api\/radio\/places\?country=IT/, (route) => {
    const one = new URL(route.request().url()).searchParams.has('place');
    const at = { continent: 'EU', countrycode: 'IT', lat: 41.9, long: 12.5 };
    const milano = { ...at, place: 'Milano', lat: 45.5, long: 9.2, stations: 9 };
    const found = roma ? [{ ...at, place: 'Roma', stations: roma }] : [];
    return route.fulfill({ json: one ? found : [milano, ...(listed ? found : [])] });
  });
  const end = { id: 96, kind: 'radio_catalog', state: 'done' };
  /** A new catalog: the end of its update on the open stream, which the page then opens again. */
  const updated = async () => {
    await expect.poll(() => streams.length).toBeGreaterThan(0);
    await streams.shift()!.fulfill({
      status: 200,
      contentType: 'text/event-stream',
      body: `event: job.finished\ndata: ${JSON.stringify(end)}\n\n`
    });
  };
  const map = page.getByRole('region', { name: 'Mappa delle radio' });
  const shows = async (total: string) => {
    await expect(page.getByRole('region', { name: total })).toBeVisible();
    await expect(map.getByText(total)).toBeVisible();
  };
  await page.goto('/radio?country=IT&place=Roma');
  await shows('2 stazioni in questo luogo');

  roma = 5;
  await updated();
  await shows('5 stazioni in questo luogo');
  await expect(map.getByRole('button', { name: 'Roma: 5 stazioni' })).toBeVisible();

  // Others have more stations now: it is looked up by its name.
  [roma, listed] = [4, false];
  await updated();
  await shows('4 stazioni in questo luogo');
  await chosen(page, ['Europa', 'Italia', 'Roma']);

  // It left the catalog: its country stays.
  roma = 0;
  await updated();
  await chosen(page, ['Europa', 'Italia', 'Tutti i luoghi']);
  await expect(page.getByRole('region', { name: '3 stazioni in Italia' })).toBeVisible();
  await expect(map.getByRole('button', { name: /^Roma/ })).toHaveCount(0);
});

test.describe('an update that fails', () => {
  // Another browser may be updating: the server answers 409, and that update fails the same way.
  test.use({ expectedErrors: [/status of 409/] });

  test('tells the admin why', async ({ page, browserName }) => {
    await newUser(page, `radio-update-failed-${browserName}`, 'admin');
    await catalog(page);
    await page.goto('/radio');
    // The update fails at once: its end must find the stream of events open.
    const nav = page.getByRole('navigation', { name: 'Navigazione principale' });
    await expect(nav.getByText('Server online', { exact: true })).toBeVisible();
    await update(page).click();
    const failed = page
      .getByRole('alert')
      .filter({ hasText: 'Aggiornamento del catalogo non riuscito' });
    await expect(failed).toBeVisible();
    // The old catalog stays.
    await expect(page.getByText('6 stazioni web in 4 paesi.')).toBeVisible();
    await expect(update(page)).toBeEnabled();
    await checkA11y(page);
  });
});
