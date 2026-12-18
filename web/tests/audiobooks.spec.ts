import type { Page } from '@playwright/test';
import type { Audiobook, AudiobookDetail } from '../src/lib/audiobooks/types';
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

test('books alone: resume an internal chapter, bookmark, pause, search and filter', async ({
  page
}) => {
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
  const hero = page.getByRole('region', { name: 'In ascolto' });
  await expect(hero.locator('button[aria-current="true"]')).toContainText('Chapter 6');
  await expect(hero).toContainText('Northern Tales · 2');
  const speed = hero.getByRole('combobox', { name: 'Velocità di riproduzione' });
  await speed.selectOption('2');
  await expect(hero).toContainText(/mancano 9 s.* a 2×/);
  await expect(hero).toContainText('22% ascoltato');
  const card = page.getByRole('article').filter({ hasText: book.title });
  await expect(card).toContainText(/mancano 9 s.* a 2×/);
  await speed.selectOption('1');
  await hero.getByRole('button', { name: /Mostra i capitoli precedenti/ }).click();
  await expect(hero.getByRole('button', { name: /Chapter 1\b/ })).toBeVisible();
  await checkA11y(page);
  const resume = hero.getByRole('button', { name: 'Riprendi' });
  await resume.focus();
  await page.keyboard.press('Enter');
  await expect(hero.locator('button[aria-current="true"]')).not.toContainText('Chapter 6');
  const saved = page.waitForRequest(
    (r) => r.method() === 'PUT' && r.url().endsWith(url + '/progress')
  );
  await hero.getByRole('button', { name: 'Pausa' }).click();
  expect((await saved).postDataJSON().position_ms).toBeGreaterThan(5200);
  await hero.getByRole('button', { name: 'Segnalibro', exact: true }).click();
  await expect(page.getByText(/Segnalibro salvato: capitolo/)).toBeVisible();
  await expect(hero.getByText('Senza nota')).toBeVisible();
  await checkA11y(page);
  const input = page.getByRole('searchbox', { name: 'Cerca negli audiolibri' });
  await input.fill('Lighthouse');
  await expect(page.getByRole('article')).toHaveCount(1);
  await page.getByRole('button', { name: /Da iniziare/ }).click();
  await expect(page.getByText('Nessun libro in questo filtro.')).toBeVisible();
  await page.getByRole('button', { name: /Tutti/ }).click();
  await page.getByRole('button', { name: 'Autore' }).click();
  await input.fill('title that does not exist');
  await expect(page.getByText('Nessun libro in questo filtro.')).toBeVisible();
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
  const bookmarks = main.getByRole('region', { name: 'Segnalibri' });
  await expect(bookmarks.getByText('Nessun segnalibro.')).toBeVisible();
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
  await expect(main.getByRole('button', { name: "Dall'inizio" })).toBeVisible();
  await main.getByRole('button', { name: 'Aggiungi segnalibro' }).click();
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
  await expect(bookmarks.getByText('Nessun segnalibro.')).toBeVisible();
  await main.getByRole('button', { name: /Altre azioni/ }).click();
  await page.getByRole('menuitem', { name: 'Segna come finito' }).click();
  await expect(main.getByRole('button', { name: 'Riascolta', exact: true })).toBeVisible();
  await main.getByRole('link', { name: 'Apri nella cartella' }).press('Enter');
  await expect(page).toHaveURL(/\/folders\/.+\?library=audiobooks$/);
  await expect(main.getByRole('link', { name: /\.mp3/ })).toHaveCount(3);
  await checkA11y(page);
  await main
    .getByRole('navigation', { name: 'Percorso' })
    .getByRole('link', { name: 'Audiolibri' })
    .click();
  await expect(main.getByRole('link', { name: 'The Open Road', exact: true })).toBeVisible();
  expect(requests).toEqual([]);
});

test('shows a series volume only once and starts a finished book again', async ({ page }) => {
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
  const series = main.getByRole('region', { name: 'Altri libri della serie Northern Tales' });
  await expect(series.getByRole('link', { name: 'Crossing', exact: true })).toBeVisible();
  await expect(main.getByRole('heading', { name: /Altri libri letti da Mia Vale/ })).toHaveCount(0);
  await main.getByRole('button', { name: 'Riascolta', exact: true }).click();
  await expect(main.locator('button[aria-current="true"]')).toContainText('Chapter 1');
  await main.getByRole('button', { name: "Dall'inizio" }).click();
  await expect(main.getByRole('button', { name: 'Pausa', exact: true })).toBeVisible();
});

test.describe('a cached book', () => {
  test.use({ expectedErrors: [/404/] });

  test('shows a refetch failure, then lets the keyboard scroll a long file list', async ({
    page
  }) => {
    await page.goto('/audiobooks');
    const hero = page.getByRole('region', { name: 'In ascolto' });
    const link = hero.getByRole('heading').getByRole('link');
    await expect(link).toBeVisible();
    const path = '/api' + (await link.getAttribute('href'));
    let missing = true;
    await page.route('**' + path, async (route) => {
      if (missing) return route.fulfill({ status: 404 });
      const response = await route.fetch();
      const detail: AudiobookDetail = await response.json();
      detail.files = Array.from({ length: 60 }, (_, i) => ({
        ...detail.files[0],
        id: i + 1,
        name: 'Chapter ' + (i + 1) + '.mp3'
      }));
      return route.fulfill({ response, json: detail });
    });
    await link.click();
    const main = page.getByRole('main');
    const retry = main.getByRole('alert').getByRole('button', { name: 'Riprova' });
    await expect(retry).toBeVisible();
    await expect(main.getByRole('heading', { name: 'Capitoli' })).toHaveCount(0);
    missing = false;
    await retry.click();
    const files = main.getByRole('region', { name: 'File', exact: true });
    await expect(files).toHaveAttribute('tabindex', '0');
    await files.focus();
    await expect(files).toBeFocused();
    await page.keyboard.press('ArrowDown');
    await expect.poll(() => files.evaluate((el) => el.scrollTop)).toBeGreaterThan(0);
    await checkA11y(page);
  });
});

test('keyboard focus stays below the compact audiobook heading', async ({ page }) => {
  await page.goto('/audiobooks');
  const heading = page.getByRole('heading', { name: 'Audiolibri', level: 1 });
  const hero = page.getByRole('region', { name: 'In ascolto' });
  const speed = hero.getByRole('combobox', { name: 'Velocità di riproduzione' });
  await speed.focus();
  await page.keyboard.press('Tab');
  await expect(hero.getByRole('button', { name: 'Segnalibro', exact: true })).toBeFocused();
  await speed.evaluate((el) => window.scrollBy(0, el.getBoundingClientRect().top - 85));
  await expect(heading).toHaveCSS('font-size', '22px');
  await page.keyboard.press('Shift+Tab');
  await expect(speed).toBeFocused();
  const top = (await heading.boundingBox())!;
  await expect
    .poll(async () => (await speed.boundingBox())!.y)
    .toBeGreaterThanOrEqual(top.y + top.height - 1);
});

for (const [locale, label] of [
  ['it-IT', 'Audiolibri'],
  ['en-US', 'Audiobooks']
]) {
  test.describe(locale, () => {
    test.use({ locale });

    test('series and author links stay on one line beside wrapping headings', async ({ page }) => {
      const book = (await library(page)).find((b) => b.title === 'Crossing')!;
      await page.goto('/audiobooks/' + book.id);
      const links = page.getByRole('main').getByRole('link', { name: label, exact: true });
      await expect(links).toHaveCount(2);
      await page.evaluate(() => document.fonts.ready);
      for (const width of [320, 360, 390, 768, 1440]) {
        await page.setViewportSize({ width, height: 844 });
        for (const link of await links.all()) {
          await expect(link).toHaveAttribute('href', '/audiobooks');
          await link.focus();
          await expect(link).toBeFocused();
          const lines = await link.evaluate((element) => {
            const range = document.createRange();
            range.selectNodeContents(element);
            return range.getClientRects().length;
          });
          expect(lines, label + ' at ' + width).toBe(1);
        }
        const main = page.getByRole('main');
        expect(await main.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
      }
      await links.last().press('Enter');
      await expect(page).toHaveURL(/\/audiobooks$/);
    });
  });
}
