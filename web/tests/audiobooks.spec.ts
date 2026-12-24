import type { Page } from '@playwright/test';
import type { Audiobook } from '../src/lib/audiobooks/types';
import { mute, userWith } from './accounts';
import { checkA11y, expect, test } from './fixtures';

test.use({ locale: 'it-IT' });
const headers = { 'sec-fetch-site': 'same-origin' };

async function library(page: Page) {
  const result = await page.request.get('/api/audiobooks');
  expect(result.status()).toBe(200);
  return (await result.json()).items as Audiobook[];
}

test.beforeEach(async ({ page, playwright, baseURL, browserName }) => {
  await userWith(page, await playwright.request.newContext({ baseURL }), 'books', {
    music: false,
    audiobooks: true,
    radio: false
  });
  await mute(page, browserName === 'firefox');
  await expect.poll(async () => (await library(page)).length).toBeGreaterThanOrEqual(3);
});

test('books alone: resume an internal chapter, pause, search and filter', async ({ page }) => {
  const book = (await library(page)).find((b) => b.kind === 'm4b')!;
  const url = '/api/audiobooks/' + book.id;
  expect(
    (await page.request.put(url + '/progress', { headers, data: { position_ms: 5200 } })).ok()
  ).toBe(true);
  const forbidden: string[] = [];
  page.on('response', (r) => {
    if (r.status() === 403 || r.url().endsWith('/api/me/queue')) forbidden.push(r.url());
  });
  await page.goto('/audiobooks');
  const card = page.getByRole('article').filter({ hasText: book.title });
  await expect(card).toContainText('Cap. 6 di 24');
  const resume = card.getByRole('button', { name: 'Riprendi ' + book.title });
  await resume.focus();
  await page.keyboard.press('Enter');
  await expect(page.locator('.topbar')).toContainText(book.title);
  await expect(page).toHaveURL(/\/audiobooks$/);
  await expect(card).not.toContainText('Cap. 6 di 24');
  const saved = page.waitForRequest(
    (r) => r.method() === 'PUT' && r.url().endsWith(url + '/progress')
  );
  await card.getByRole('button', { name: 'Metti in pausa ' + book.title }).click();
  expect((await saved).postDataJSON().position_ms).toBeGreaterThan(5200);
  const opener = page.getByRole('banner').getByRole('button', { name: /^Apri il player:/ });
  await opener.click();
  const panel = page.getByRole('region', { name: 'Player', exact: true });
  const speed = panel.getByRole('combobox', { name: /Velocità di lettura/ });
  await speed.click();
  await page.getByRole('option', { name: '2×', exact: true }).click();
  await expect(speed).toHaveAccessibleName('Velocità di lettura 2×');
  // The label changes before the menu leaves the DOM. Until then the panel ignores Escape.
  await expect(page.locator('.menu')).toHaveCount(0);
  await panel.getByRole('button', { name: 'Riduci il player' }).press('Escape');
  await expect(opener).toBeFocused();
  await checkA11y(page);
  const input = page.getByRole('searchbox', { name: 'Cerca negli audiolibri' });
  await input.fill('Lighthouse');
  await expect(page.getByRole('article')).toHaveCount(1);
  await page.getByRole('button', { name: /Da iniziare/ }).click();
  await expect(page.getByText('Nessun audiolibro in questo filtro.')).toBeVisible();
  await page.getByRole('button', { name: /Tutti/ }).click();
  await input.fill('title that does not exist');
  await expect(page.getByText('Nessun audiolibro in questo filtro.')).toBeVisible();
  expect(forbidden).toEqual([]);
});

test('file chapters, a note and the folder of a book without a narrator', async ({ page }) => {
  const book = (await library(page)).find((b) => b.kind === 'files' && !b.narrators.length)!;
  const main = page.getByRole('main');
  const requests: string[] = [];
  page.on('request', (req) => {
    const path = new URL(req.url()).pathname;
    if (path === '/api/folders' || path === '/api/me/queue') requests.push(path);
  });
  await page.goto('/audiobooks/' + book.id);
  await expect(main.getByRole('heading', { name: book.title, level: 1 })).toBeVisible();
  await expect(main).not.toContainText('letto da');
  await expect(main.getByRole('heading', { name: /Altri libri letti da/ })).toHaveCount(0);
  const marksTab = main.getByRole('tab', { name: /Segnalibri/ });
  await marksTab.click();
  const bookmarks = main.getByRole('tabpanel', { name: /Segnalibri/ });
  await expect(bookmarks.getByText(/Nessun segnalibro in questo libro/)).toBeVisible();
  await checkA11y(page);
  const files = new Set<string>();
  page.on('request', (r) => {
    const path = new URL(r.url()).pathname;
    if (path.startsWith('/api/audiobooks/' + book.id + '/files/') && r.method() === 'GET')
      files.add(path);
  });
  await main.getByRole('button', { name: 'Inizia', exact: true }).click();
  await expect.poll(() => files.size, { timeout: 10000 }).toBeGreaterThan(1);
  const progress = page.waitForResponse(
    (r) => r.request().method() === 'PUT' && r.url().endsWith('/progress')
  );
  await main.getByRole('button', { name: 'Pausa', exact: true }).click();
  expect((await progress).ok()).toBe(true);
  await page.reload();
  await expect(main.getByRole('button', { name: /Riprendi · cap. [23]/ })).toBeVisible();
  await expect(main.getByRole('button', { name: "Dall'inizio", exact: true })).toBeVisible();
  await marksTab.click();
  await main.getByRole('button', { name: 'Nuovo segnalibro' }).click();
  await expect(bookmarks.getByText('Senza nota')).toBeVisible();
  await bookmarks.getByRole('button', { name: 'Modifica la nota' }).click();
  const dialog = page.getByRole('dialog');
  await dialog.getByRole('textbox').fill('Appunto');
  await checkA11y(page);
  await dialog.getByRole('button', { name: 'Salva' }).click();
  await expect(bookmarks.getByText('Appunto')).toBeVisible();
  await bookmarks.getByRole('button', { name: 'Modifica la nota' }).click();
  await dialog.getByRole('textbox').fill('Nuovo testo');
  await dialog.getByRole('textbox').press('Enter');
  await expect(bookmarks.getByText('Nuovo testo')).toBeVisible();
  await bookmarks.getByRole('button', { name: 'Elimina il segnalibro' }).click();
  await expect(bookmarks.getByText(/Nessun segnalibro in questo libro/)).toBeVisible();
  await main.getByRole('button', { name: 'Altre azioni per ' + book.title }).click();
  await page.getByRole('menuitem', { name: 'Segna come finito' }).click();
  await expect(main.getByRole('button', { name: 'Riascolta', exact: true })).toBeVisible();
  await main.getByRole('button', { name: 'Altre azioni per ' + book.title }).click();
  await expect(page.getByRole('menuitem', { name: 'Apri la cartella' })).toHaveCount(0);
  expect(requests).toEqual([]);
});

test('starts a finished volume again from its first chapter', async ({ page }) => {
  const book = (await library(page)).find((b) => b.kind === 'm4b')!;
  expect(
    (
      await page.request.put('/api/audiobooks/' + book.id + '/progress', {
        headers,
        data: { position_ms: book.duration_ms }
      })
    ).ok()
  ).toBe(true);
  await page.goto('/audiobooks/' + book.id);
  const main = page.getByRole('main');
  const series = main.getByRole('region', { name: 'Northern Tales' });
  await expect(series.getByRole('link', { name: 'Crossing', exact: true })).toBeVisible();
  await expect(main.getByRole('heading', { name: /Altri libri letti da Mia Vale/ })).toHaveCount(0);
  await main.getByRole('button', { name: 'Riascolta', exact: true }).click();
  await expect(main.locator('button[aria-current="true"]')).toContainText('Capitolo 1');
  await main.getByRole('button', { name: "Dall'inizio", exact: true }).click();
  await expect(main.getByRole('button', { name: 'Pausa', exact: true })).toBeVisible();
});

test('the main resume button keeps the position after automatic completion', async ({ page }) => {
  // Allow both progress checks to use their full timeout under load.
  test.setTimeout(90_000);
  const book = (await library(page)).find((b) => b.title === 'The Open Road')!;
  const url = '/api/audiobooks/' + book.id;
  const at = book.duration_ms - 90_000;
  const mark = await page.request.post(url + '/bookmarks', {
    headers,
    data: { position_ms: at, note: 'Ultimi 90 secondi' }
  });
  expect(mark.ok()).toBe(true);
  await page.goto('/audiobooks/' + book.id);
  const main = page.getByRole('main');
  const bar = main.getByRole('progressbar', { name: 'Avanzamento' });
  const pauseAfter = async (position: number) => {
    // One whole percentage point takes about three seconds of audio after playback starts.
    await expect
      .poll(async () => Number(await bar.getAttribute('aria-valuenow')), { timeout: 30_000 })
      .toBeGreaterThan(Math.round((100 * position) / book.duration_ms));
    const saved = page.waitForResponse(
      (r) => r.url().endsWith(url + '/progress') && r.request().method() === 'PUT'
    );
    await main.getByRole('button', { name: 'Pausa', exact: true }).click();
    const progress = await (await saved).json();
    expect(progress.finished).toBe(true);
    expect(progress.position_ms).toBeGreaterThan(position);
    expect(progress.position_ms).toBeLessThan(position + 15_000);
    return progress.position_ms;
  };
  await main.getByRole('tab', { name: /Segnalibri/ }).click();
  await main.getByRole('button', { name: /Ultimi 90 secondi/ }).click();
  const paused = await pauseAfter(at);
  await main.getByRole('button', { name: /^Riprendi · cap\. 3/ }).click();
  await pauseAfter(paused);
  await checkA11y(page);
});

test('replay starts at zero after automatic completion before the end', async ({ page }) => {
  const book = (await library(page)).find((b) => b.title === 'The Open Road')!;
  const url = '/api/audiobooks/' + book.id;
  const position_ms = book.duration_ms - 90_000;
  const result = await page.request.put(url + '/progress', { headers, data: { position_ms } });
  expect(await result.json()).toMatchObject({ finished: true, position_ms });
  await page.goto('/audiobooks/' + book.id);
  const main = page.getByRole('main');
  await main.getByRole('button', { name: 'Riascolta', exact: true }).click();
  // Wait for actual playback in the long chapter before pausing and reading the save.
  await expect(main.getByRole('progressbar', { name: 'Avanzamento' })).toHaveAttribute(
    'aria-valuenow',
    /^[23]$/,
    { timeout: 15_000 }
  );
  const saved = page.waitForResponse(
    (r) => r.url().endsWith(url + '/progress') && r.request().method() === 'PUT'
  );
  await main.getByRole('button', { name: 'Pausa', exact: true }).click();
  const progress = await (await saved).json();
  expect(progress.finished).toBe(false);
  expect(progress.position_ms).toBeLessThan(15_000);
  await checkA11y(page);
});

test.describe('a cached book', () => {
  test.use({ expectedErrors: [/404/] });

  test('shows a refetch failure and restores the book on retry', async ({ page }) => {
    await page.goto('/audiobooks');
    const link = page.getByRole('article').first().locator('a.title');
    await expect(link).toBeVisible();
    const path = '/api' + (await link.getAttribute('href'));
    await link.click();
    await expect(page.getByRole('tab', { name: /Capitoli/ })).toBeVisible();
    await page.goBack();
    await expect(link).toBeVisible();
    let missing = true;
    await page.route('**' + path, async (route) => {
      if (missing) return route.fulfill({ status: 404 });
      return route.continue();
    });
    await link.click();
    const main = page.getByRole('main');
    const retry = main.getByRole('alert').getByRole('button', { name: 'Riprova' });
    await expect(retry).toBeVisible();
    await expect(main.getByRole('tab', { name: /Capitoli/ })).toHaveCount(0);
    missing = false;
    await retry.click();
    await expect(main.getByRole('region', { name: 'Audiolibro', exact: true })).toBeVisible();
    await checkA11y(page);
  });
});

test('details and series identify the current book and separate other titles by the first author', async ({
  page
}) => {
  const book = (await library(page)).find((b) => b.title === 'Crossing')!;
  await page.goto('/audiobooks/' + book.id);
  const details = page.getByRole('region', { name: 'Dettagli' });
  await expect(details.getByText('Letto da')).toBeVisible();
  await expect(details.getByText('Mia Vale')).toBeVisible();
  await expect(details.getByText('Northern Tales · 1')).toBeVisible();
  const section = page.getByRole('region', { name: 'Northern Tales' });
  await expect(section.getByText('Serie · 2 libri')).toBeVisible();
  await page.getByRole('link', { name: 'Northern Tales · 1' }).click();
  await expect(page).toHaveURL(/#serie$/);
  await expect(section.getByRole('heading')).toBeInViewport();
  await expect(section.getByRole('link')).toHaveText(['Crossing', 'The Lighthouse']);
  await expect(section.locator('.volume')).toHaveText(['1', '2']);
  const first = section.getByRole('article').first();
  await expect(first).toContainText('Questo libro');
  expect((await first.locator('.volume').boundingBox())?.width).toBe(26);
  await expect(first.locator('.art')).toHaveCSS('outline-width', '2px');
  await expect(first.getByRole('button')).toHaveCount(0);
  await expect(section.getByRole('button', { name: 'Inizia The Lighthouse' })).toHaveCount(1);
  const others = page.getByRole('region', { name: 'Altri libri di Ada North' });
  await expect(others.getByRole('article').getByRole('link')).toHaveText(['The Open Road']);
  await expect(others.getByRole('button')).toHaveCount(0);
  await checkA11y(page);
  await others.getByRole('article').getByRole('link').click();
  await expect(page.getByRole('heading', { name: 'The Open Road', level: 1 })).toBeVisible();
  await expect(details.getByText('Letto da')).toHaveCount(0);
  await expect(details.getByText('Serie')).toHaveCount(0);
  await expect(section).toHaveCount(0);
  await expect(others.getByRole('article').getByRole('link')).toHaveCount(2);
  for (const name of ['Crossing', 'The Lighthouse'])
    await expect(others.getByRole('link', { name })).toBeVisible();
  await checkA11y(page);
});

for (const locale of ['it-IT', 'en-US']) {
  test.describe(locale, () => {
    test.use({ locale });
    test('the series menu links to the volumes and both grids fit narrow screens', async ({
      page
    }) => {
      await page.goto('/audiobooks?sort=title');
      const card = page.getByRole('article').filter({ hasText: 'Crossing' });
      await card.hover();
      await card.getByRole('button', { name: /Altre azioni|More actions/ }).click();
      await page.getByRole('menuitem', { name: /Vai alla serie|Go to series/ }).click();
      await expect(page).toHaveURL(/\/audiobooks\/\d+#serie$/);
      await expect(page.locator('#serie h2')).toBeInViewport();
      await expect(page.locator('#serie article')).toHaveCount(2);
      await page.evaluate(() => document.fonts.ready);
      for (const width of [320, 360, 390, 768, 1440]) {
        await page.setViewportSize({ width, height: 844 });
        expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(
          true
        );
      }
    });
  });
}

test('the expanded sidebar leaves room for the book title and resume label', async ({ page }) => {
  await page.setViewportSize({ width: 1180, height: 900 });
  const book = (await library(page)).find((b) => b.title === 'The Lighthouse')!;
  const path = '/audiobooks/' + book.id;
  const saved = await page.request.put('/api' + path + '/progress', {
    headers,
    data: { position_ms: 6300 }
  });
  expect(saved.ok()).toBe(true);
  await page.goto(path);
  await expect(page.getByRole('button', { name: 'Riduci il menu' })).toBeVisible();
  const hero = page.getByRole('region', { name: 'Audiolibro', exact: true });
  const title = hero.getByRole('heading', { name: 'The Lighthouse' });
  const resume = hero.getByRole('button', { name: /Riprendi/ });
  await expect(resume).toBeVisible();
  await page.evaluate(() => document.fonts.ready);
  for (const text of [title, resume.locator('.label')]) {
    const fits = await text.evaluate((el) => {
      const range = document.createRange();
      range.selectNodeContents(el);
      return range.getClientRects().length === 1 && el.scrollWidth <= el.clientWidth;
    });
    expect(fits).toBe(true);
  }
  await expect(hero.locator('.plot')).toHaveCSS('border-left-width', '0px');
  await checkA11y(page);
});
