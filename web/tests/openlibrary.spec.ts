import { checkA11y, expect, test } from './fixtures';
import { action, bookPage, button, more, pill, plot, viaMenu } from './openlibrary-fake';
import { hold } from './long-lists';

test.use({ locale: 'it-IT' });

// A refresh can still be reading the new book details when the toast appears.
// Finish its route before Playwright disposes the response. A failed test can hold a route.
test.afterEach(async ({ page }, info) => {
  if (info.status === 'passed') await page.unrouteAll({ behavior: 'wait' });
});

test('choose a work, edition and mode by keyboard, import the synopsis and refresh', async ({
  page
}) => {
  const { searches, previews, imports, provider } = await bookPage(page);
  const panel = await viaMenu(page);
  const field = panel.getByRole('searchbox', {
    name: 'Titolo, autore o ISBN da cercare su Open Library'
  });
  await expect(field).toHaveValue('The Lighthouse Ada');
  expect(searches).toEqual([{ q: '', page: 1 }]);
  await expect(panel.getByRole('status')).toHaveText('3 risultati per «The Lighthouse Ada»');
  await expect(panel.locator('[aria-current=step]')).toContainText('Cerca');
  const radios = panel.getByRole('radio');
  await expect(radios.first()).toContainText('1980 · 51 edizioni · italiano, inglese +1');
  await expect(radios.first().locator('img')).toHaveAttribute(
    'src',
    '/api/openlibrary/covers/93?size=128'
  );
  await checkA11y(page);
  await page.keyboard.press('Tab');
  await page.keyboard.press('Tab');
  await expect(radios.first()).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(radios.nth(1)).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(panel.getByRole('table', { name: 'Confronto dei dati' })).toBeVisible();
  await expect(panel.locator('[aria-current=step]')).toContainText('Confronta');
  expect(previews[0]).toMatchObject({ work_id: 'OL2W', mode: 'replace' });
  const cover = panel.getByRole('switch');
  await expect(cover).toBeChecked();
  await cover.press('Space');
  await expect(cover).not.toBeChecked();
  await button(page, 'Mostra altre edizioni').press('Enter');
  await expect.poll(() => previews.at(-1)?.editions_offset).toBe(50);
  await expect(button(page, 'Mostra altre edizioni')).toHaveCount(0);
  const editions = panel.getByRole('combobox');
  await editions.press('Enter');
  await page.keyboard.press('End');
  await page.keyboard.press('Enter');
  await expect(editions).toContainText('2031');
  await expect.poll(() => previews.at(-1)?.edition_id).toBe('OL51M');
  await panel.getByRole('radio', { name: /Sostituisci/ }).press('ArrowRight');
  await expect.poll(() => previews.at(-1)).toMatchObject({ edition_id: 'OL51M', mode: 'fill' });
  await expect(panel.getByText('Resta il tuo')).toBeVisible();
  await expect(cover).not.toBeChecked();
  await button(page, 'Mostra tutto').press('Enter');
  await expect(button(page, 'Mostra meno')).toHaveAttribute('aria-expanded', 'true');
  await checkA11y(page);
  const release = await hold(page, '**/openlibrary/import');
  const save = button(page, 'Importa metadati');
  await save.press('Enter');
  await expect(save).toBeDisabled();
  await expect(save).toHaveAttribute('aria-busy', 'true');
  release();
  await expect(panel).toBeHidden();
  const body = { work_id: 'OL2W', edition_id: 'OL51M', mode: 'fill', use_cover: false };
  expect(imports).toEqual([body]);
  await expect(page.getByText('Metadati importati da Open Library: Il faro')).toBeVisible();
  await expect(page.locator('.plot')).toContainText(plot);
  await expect(pill(page)).toHaveCount(0);
  await viaMenu(page);
  await expect(panel.getByText(/Dati di Open Library del .* · Il faro/)).toBeVisible();
  await expect(button(page, 'Aggiorna da Open Library')).toBeEnabled();
  provider.plot = 'Una luce fra le onde.';
  await button(page, 'Aggiorna da Open Library').press('Enter');
  await expect(panel).toBeHidden();
  expect(imports[1]).toEqual({ ...body, refresh: true });
  await expect(page.getByText('Metadati aggiornati da Open Library.')).toBeVisible();
  await expect(page.locator('.plot')).toContainText(provider.plot);
});

test('pagination, absent cover, return focus and an ISBN on a phone', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  const { searches, previews, imports } = await bookPage(page);
  await pill(page).press('Enter');
  const panel = page.getByRole('dialog');
  const field = panel.getByRole('searchbox');
  await expect(field).toBeFocused();
  await field.fill('many');
  await field.press('Enter');
  const moreResults = button(page, 'Altri risultati');
  await moreResults.press('Enter');
  const results = panel.getByRole('radio');
  await expect(results).toHaveCount(11);
  expect(searches.at(-1)).toMatchObject({ q: 'many', page: 2 });
  await expect(results.first()).toBeFocused();
  await results.first().press('End');
  await expect(results.last()).toBeFocused();
  await page.keyboard.press('Home');
  await expect(results.first()).toBeFocused();
  await results.nth(2).press('Space');
  await page.keyboard.press('Enter');
  await expect(panel.getByRole('switch')).toBeDisabled();
  await expect(panel.getByRole('switch')).not.toBeChecked();
  await button(page, 'Indietro').press('Enter');
  await expect(results.nth(2)).toBeFocused();
  await field.fill('9780140328721');
  await field.press('Enter');
  await expect(panel.getByRole('status')).toHaveText('1 risultato per «9780140328721»');
  await checkA11y(page);
  await button(page, 'Continua').press('Enter');
  await expect(panel.getByRole('combobox')).toContainText('1982');
  expect(previews.at(-1)?.edition_id).toBe('OL2M');
  expect(await panel.locator('caption').evaluate((el) => el.clientWidth)).toBeGreaterThan(220);
  expect(await panel.locator('.select-label').evaluate((el) => el.clientHeight)).toBeLessThan(30);
  await expect(panel.getByRole('switch')).toBeChecked();
  expect(
    await panel.locator('.dialog-body').evaluate((el) => el.scrollWidth <= el.clientWidth)
  ).toBe(true);
  await checkA11y(page);
  await button(page, 'Importa metadati e copertina').press('Enter');
  await expect(panel).toBeHidden();
  await expect(page.locator('.plot')).toContainText(plot);
  const readMore = page.locator('.plot [aria-expanded]');
  await expect(readMore).toBeVisible();
  await expect(page.locator('.plot > .label')).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(readMore).toBeFocused();
  expect(imports[0]).toMatchObject({
    work_id: 'OL1W',
    edition_id: 'OL2M',
    use_cover: true,
    mode: 'replace'
  });
  await expect(
    page.getByText('Metadati e copertina importati da Open Library: Il faro')
  ).toBeVisible();
});

test('a late default search cannot overwrite a newer empty result', async ({ page }) => {
  await bookPage(page);
  const search = '**/openlibrary/search';
  const release = await hold(page, search);
  await pill(page).press('Enter');
  await expect(page.getByText('Ricerca su Open Library…')).toBeVisible();
  const field = page.getByRole('dialog').getByRole('searchbox');
  await field.fill('none');
  await page.route(search, (route) =>
    route.fulfill({ json: { results: [], total: 0, page: 1, query: 'none' } })
  );
  await field.press('Enter');
  await expect(page.getByText('Nessun libro trovato su Open Library')).toBeVisible();
  const done = page.waitForResponse((r) => r.url().endsWith('/openlibrary/search'));
  release();
  await done;
  await expect(field).toHaveValue('none');
  await expect(button(page, 'Continua')).toBeDisabled();
  await checkA11y(page);
});

for (const enabled of [false, true]) {
  test(
    'no entry point without ' + (enabled ? 'the admin role' : 'the provider'),
    async ({ page }) => {
      const { searches } = await bookPage(page, enabled, enabled ? 'user' : 'admin');
      await expect(pill(page)).toHaveCount(0);
      await more(page).press('Enter');
      await expect(page.getByRole('menu')).toBeVisible();
      await expect(action(page)).toHaveCount(0);
      expect(searches).toHaveLength(0);
      await checkA11y(page);
    }
  );
}

test('the catalogue menu opens the panel and takes focus again on Escape', async ({ page }) => {
  await bookPage(page);
  await page.goto('/audiobooks');
  const card = page.getByRole('article').filter({ hasText: 'The Lighthouse' });
  await card.getByRole('link', { name: 'The Lighthouse' }).focus();
  await viaMenu(page);
  await page.keyboard.press('Escape');
  await expect(more(page)).toBeFocused();
});

test.describe('provider errors', () => {
  test.use({ expectedErrors: [/status of (502|409)/] });
  test('undo uses the confirmed revision and reports when another import replaced it', async ({
    page
  }) => {
    await bookPage(page);
    const panel = await viaMenu(page);
    await button(page, 'Continua').press('Enter');
    await button(page, 'Importa metadati e copertina').press('Enter');
    await expect(panel).toBeHidden();
    await page.route('**/openlibrary/import', (route) =>
      route.fulfill({ status: 409, json: { error: { code: 'stale_import' } } })
    );
    await page
      .locator('.toast')
      .getByRole('button', { name: 'Annulla', exact: true })
      .press('Enter');
    await expect(
      page.getByText('Questa importazione non è più attuale.', { exact: false })
    ).toBeVisible();
    await checkA11y(page);
  });

  test('retry in place, then handle a disabled service', async ({ page }) => {
    await bookPage(page);
    for (const step of ['search', 'preview', 'import']) {
      const status = step === 'import' ? 409 : 502;
      await page.route(
        '**/openlibrary/' + step,
        (route) =>
          route.fulfill({
            status,
            json: { error: { code: 'unavailable', message: 'Unavailable' } }
          }),
        { times: 1 }
      );
    }
    const panel = await viaMenu(page);
    for (const step of ['Cerca', 'Confronta']) {
      await expect(panel.getByRole('alert')).toContainText('Open Library non risponde');
      await expect(panel.locator('[aria-current=step]')).toContainText(step);
      await button(page, 'Riprova').press('Enter');
      if (step === 'Cerca') {
        await expect(button(page, 'Continua')).toBeEnabled();
        await button(page, 'Continua').press('Enter');
      }
    }
    await button(page, 'Importa metadati e copertina').press('Enter');
    await expect(panel).toBeHidden();
    await expect(page.getByText('Open Library è spento nelle impostazioni.')).toBeVisible();
  });
});

test.describe('English', () => {
  test.use({ locale: 'en-US' });
  test('search, compare and cancel from the book page', async ({ page }) => {
    await bookPage(page, true, 'admin', true);
    await page.getByRole('button', { name: 'Search metadata' }).press('Enter');
    const panel = page.getByRole('dialog', { name: 'Metadata from Open Library' });
    await expect(panel.getByRole('status')).toHaveText('3 results for “The Lighthouse Ada”');
    await button(page, 'Continue').press('Enter');
    await expect(panel.getByRole('table', { name: 'Data comparison' })).toContainText('Synopsis');
    await expect(panel.getByRole('switch')).not.toBeChecked();
    await button(page, 'Cancel').press('Enter');
    await expect(panel).toBeHidden();
  });
});

test('rechecks synopsis overflow when a refresh leaves the clamped height unchanged', async ({
  page
}) => {
  const { provider } = await bookPage(page);
  const lines = (count: number) =>
    Array.from({ length: count }, (_, i) => 'Riga ' + (i + 1)).join('\n');
  const synopsis = page.locator('.plot .collapsed');
  const readMore = page.getByRole('button', { name: 'Leggi tutto', exact: true });
  provider.plot = lines(9);
  await viaMenu(page);
  await expect(button(page, 'Continua')).toBeEnabled();
  await button(page, 'Continua').press('Enter');
  await button(page, 'Importa metadati e copertina').press('Enter');
  await expect(synopsis).toHaveText(provider.plot);
  await page.evaluate(() => document.fonts.ready.then(() => undefined));
  const height = await synopsis.evaluate((el) => el.clientHeight);
  await expect(readMore).toHaveCount(0);

  for (const count of [15, 9]) {
    provider.plot = lines(count);
    await viaMenu(page);
    const refresh = button(page, 'Aggiorna da Open Library');
    await expect(refresh).toBeEnabled();
    await refresh.press('Enter');
    await expect(synopsis).toHaveText(provider.plot);
    await expect(readMore).toHaveCount(count === 15 ? 1 : 0);
    expect(await synopsis.evaluate((el) => el.clientHeight)).toBe(height);
  }
});

test('undo uses the same book after an import', async ({ page }) => {
  await bookPage(page);
  const panel = await viaMenu(page);
  await button(page, 'Continua').press('Enter');
  await button(page, 'Importa metadati e copertina').press('Enter');
  await expect(panel).toBeHidden();
  const book = new URL(page.url()).pathname;
  const requests: { method: string; body: unknown }[] = [];
  await page.route('**/api' + book + '/openlibrary/import', async (route) => {
    requests.push({ method: route.request().method(), body: route.request().postDataJSON() });
    await route.fulfill({ status: 204 });
  });
  const action = page.locator('.toast').getByRole('button', { name: 'Annulla', exact: true });
  await expect(action).toBeVisible();
  await checkA11y(page);
  await action.press('Enter');
  await expect(page.getByText('Importazione da Open Library annullata.')).toBeVisible();
  expect(requests).toEqual([{ method: 'DELETE', body: { revision: 'confirmed-1' } }]);
});
