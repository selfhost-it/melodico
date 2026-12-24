import type { Page } from '@playwright/test';
import type { Audiobook } from '../src/lib/audiobooks/types';
import { mute, newUser, signInAs, userWith } from './accounts';
import { hold } from './long-lists';
import { progress } from './home-books';
import { checkA11y, expect, signIn, test } from './fixtures';

test.use({ locale: 'it-IT', viewport: { width: 1440, height: 900 } });

const hero = (page: Page) => page.getByRole('region', { name: 'Autore', exact: true });
const path = '/authors/1';
const detail = '**/api/audiobooks/authors/1';
async function library(page: Page): Promise<Audiobook[]> {
  return (await (await page.request.get('/api/audiobooks')).json()).items;
}

test('the author page follows the ordered series, other books and live playback', async ({
  page,
  playwright,
  baseURL,
  browserName
}) => {
  await userWith(page, await playwright.request.newContext({ baseURL }), 'author', {
    music: false,
    audiobooks: true,
    radio: false
  });
  await mute(page, browserName === 'firefox');
  await expect.poll(async () => (await library(page)).length).toBe(3);
  await page.goto('/authors');
  const release = await hold(page, detail + '/similar');
  const loaded = page.waitForResponse(detail);
  await page.getByRole('link', { name: 'Ada North' }).click();
  await loaded;
  await expect(page.locator('main [aria-busy="true"]')).toBeVisible();
  release();
  await expect(page).toHaveURL(/\/authors\/1$/);
  await expect(page).toHaveTitle('Ada North – melodico');
  await expect(page.getByRole('heading', { level: 1, name: 'Ada North' })).toBeFocused();
  await expect(hero(page)).toContainText('3 libri · 1 serie ·');
  await expect(hero(page).getByRole('button', { name: 'Altre azioni per Ada North' })).toHaveCount(
    0
  );
  const stats = page.getByRole('region', { name: 'I tuoi ascolti di questo autore' });
  await expect(stats.getByRole('term')).toHaveText([
    'Libri finiti',
    'Ore ascoltate',
    'Ore da ascoltare',
    'Letto da'
  ]);
  await expect(stats.getByRole('definition')).toHaveText(['0 di 3', '0 min', /.+/, 'Mia Vale']);
  await expect(page.getByText(/Foto, biografia e altre opere di Ada North/)).toBeVisible();
  const series = page.getByRole('region', { name: 'Northern Tales' });
  await expect(series.getByRole('link')).toHaveText(['Crossing', 'The Lighthouse']);
  const volumes = series.locator('.volume');
  await expect(volumes).toHaveText(['1', '2']);
  expect(await volumes.first().boundingBox()).toMatchObject({ width: 26, height: 26 });
  await expect(series.locator('.cover').first()).toHaveCSS('aspect-ratio', '5 / 7');
  await expect(series).toContainText('Serie · 2 libri · 0 di 2 finiti');
  await expect(
    page.getByRole('region', { name: 'Altri libri nella tua libreria' }).getByRole('link')
  ).toHaveText('The Open Road');
  await expect(page.getByText(/stesso genere/)).toHaveCount(0);
  await checkA11y(page);
  await hero(page).getByRole('button', { name: 'Inizia · Crossing' }).click();
  await hero(page).getByRole('button', { name: 'Pausa · Crossing' }).click();
  await expect(hero(page).getByRole('button', { name: 'Riprendi · Crossing' })).toBeVisible();
  await expect(series.locator('.progress')).toHaveCSS('height', '4px');
  await expect(page).toHaveURL(/\/authors\/1$/);
});

test('finished volumes and replay, then search the book catalogue', async ({ page }) => {
  await newUser(page, 'author-done');
  await expect.poll(async () => (await library(page)).length).toBe(3);
  await page.goto(path);
  await expect(hero(page)).toBeVisible();
  for (const book of await library(page)) {
    const response = await page.request.put('/api/audiobooks/' + book.id + '/progress', {
      headers: { 'sec-fetch-site': 'same-origin' },
      data: { position_ms: book.duration_ms }
    });
    expect(response.ok()).toBe(true);
  }
  await page.reload();
  await expect(hero(page).getByRole('button', { name: 'Riascolta · Crossing' })).toBeVisible();
  await expect(page.getByText('Serie · 2 libri · tutti finiti')).toBeVisible();
  await page.keyboard.press('ControlOrMeta+k');
  const field = page.getByRole('searchbox', { name: 'Cerca negli audiolibri' });
  await expect(field).toBeFocused();
  await field.fill('Lighthouse');
  await expect(page).toHaveURL(/\/audiobooks$/);
  await expect(field).toHaveValue('Lighthouse');
  await expect(page.getByRole('main').getByRole('article')).toHaveCount(1);
});

test('biographies are plain text and expand only past four lines, including on phones', async ({
  page
}) => {
  await signIn(page);
  let bio = '<b>Biography</b>\n' + 'Long biography. '.repeat(130);
  await page.route(detail, (route) =>
    route.fulfill({ json: { id: 1, name: 'Ada North', tag_name: 'Ada North', bio } })
  );
  await page.goto(path);
  const text = page.locator('#author-bio');
  const more = page.getByRole('button', { name: 'Leggi tutto' });
  await expect(more).toBeVisible();
  expect(
    await text.evaluate((el) =>
      Math.round(el.clientHeight / parseFloat(getComputedStyle(el).lineHeight))
    )
  ).toBe(4);
  await expect(text).toContainText('<b>Biography</b>');
  await more.click();
  await expect(text).toBeFocused();
  await expect(more).toHaveCount(0);
  await checkA11y(page);
  bio = 'Short biography.';
  await page.reload();
  await expect(text).toHaveText(bio);
  await expect(more).toHaveCount(0);
  for (const width of [390, 320]) {
    await page.setViewportSize({ width, height: 844 });
    await expect(hero(page)).toHaveCSS('flex-direction', 'column');
    await expect
      .poll(() => page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth))
      .toBeLessThanOrEqual(0);
    await checkA11y(page);
  }
});

test('shared genres link to the other author and omit unrelated credits', async ({ page }) => {
  await signIn(page);
  const [book] = await library(page);
  await page.route('**/api/audiobooks?sort=added*', (route) =>
    route.fulfill({
      json: { total: 1, items: [{ ...book, author_ids: [1, 2], genre: 'Fantasy', series: null }] }
    })
  );
  await page.route('**/api/audiobooks/authors/1/similar', (route) =>
    route.fulfill({ json: [{ id: 2, name: 'Mia Vale', count: 1, titles: [book] }] })
  );
  await page.route('**/api/audiobooks/authors/2', (route) =>
    route.fulfill({ json: { id: 2, name: 'Mia Vale', tag_name: 'Mia Vale' } })
  );
  await page.goto(path);
  await expect(hero(page)).toContainText('Autore · Fantasy');
  await expect(
    page.getByRole('heading', { name: 'Libri nella tua libreria', exact: true })
  ).toBeVisible();
  const link = page.getByRole('region', { name: /stesso genere/ }).getByRole('link');
  await expect(link).toContainText('Mia Vale');
  await expect(link).toContainText('1 libro');
  await checkA11y(page);
  await link.click();
  await expect(page.getByRole('heading', { level: 1, name: 'Mia Vale' })).toBeFocused();
});

test.describe('missing and unavailable details', () => {
  test.use({ expectedErrors: [/status of (404|422)/] });
  test('retry and missing author', async ({ page }) => {
    await signIn(page);
    await page.route(
      detail,
      (route) => route.fulfill({ status: 422, json: { error: { code: 'invalid_request' } } }),
      { times: 1 }
    );
    await page.goto(path);
    await page.getByRole('button', { name: 'Riprova' }).click();
    await expect(hero(page)).toBeVisible();
    await page.goto('/authors/999');
    await expect(page.getByText('Autore non trovato')).toBeVisible();
    await checkA11y(page);
  });
});

test('no author query without audiobook access', async ({ page, playwright, baseURL }) => {
  await userWith(page, await playwright.request.newContext({ baseURL }), 'author-none', {
    music: true,
    audiobooks: false,
    radio: false
  });
  const requests: string[] = [];
  page.on('request', (r) => {
    if (r.url().includes('/api/audiobooks')) requests.push(r.url());
  });
  await page.goto(path);
  await expect(page.getByText('Non hai accesso a questa libreria.')).toBeVisible();
  expect(requests).toEqual([]);
  await checkA11y(page);
});

test('opening an author resumes a different volume started on another device', async ({
  page,
  request,
  browserName
}) => {
  const username = await newUser(page, 'author-remote');
  await signInAs({ request }, username);
  await mute(page, browserName === 'firefox');
  await expect.poll(async () => (await library(page)).length).toBe(3);
  await page.goto('/authors');
  const link = page.getByRole('link', { name: 'Ada North' });
  await expect(link).toBeVisible();
  await progress({ request }, 'The Lighthouse', 6000);
  await link.click();
  const play = hero(page).getByRole('button', { name: 'Riprendi · The Lighthouse' });
  await expect(play).toBeVisible();
  await play.click();
  await expect(hero(page).getByRole('button', { name: 'Pausa · The Lighthouse' })).toBeVisible();
});
