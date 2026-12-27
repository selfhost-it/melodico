import type { Page } from '@playwright/test';
import { newUser } from './accounts';
import { checkA11y, expect, signIn, test, withinToastLife } from './fixtures';
import { longAuthors } from './long-lists';
import { fakeAuthor, bio, searchRoute } from './openlibrary-author-fake';

test.use({ locale: 'it-IT', viewport: { width: 1440, height: 900 } });
const dialog = (page: Page) => page.getByRole('dialog', { name: 'Autore da Open Library' });
const more = (page: Page) =>
  page
    .getByRole('region', { name: 'Autore', exact: true })
    .getByRole('button', { name: /Altre azioni/ });
const lookup = (page: Page) => page.getByRole('button', { name: 'Cerca i metadati' });
const action = (page: Page) => page.getByRole('menuitem', { name: 'Cerca i metadati' });

test('the biography searches by tag and imports the picked author by keyboard', async ({
  page
}) => {
  await signIn(page);
  const { searches, links } = await fakeAuthor(page);
  await page.goto('/authors/1');
  await lookup(page).click();
  const panel = dialog(page);
  const field = panel.getByRole('searchbox', { name: 'Nome da cercare su Open Library' });
  await expect(field).toBeFocused();
  await expect(field).toHaveValue('Ada North');
  await expect(field).toHaveAttribute('maxlength', '200');
  const results = panel.getByRole('radiogroup', { name: 'Autori di Open Library' });
  const choices = results.getByRole('radio');
  await expect(choices).toHaveCount(2);
  expect(searches).toEqual([{ q: 'Ada North', page: 1 }]);
  await expect(results).toContainText('1940 – 2021 · 24 opere · The Lighthouse');
  await expect(results).not.toContainText('Third alias');
  await checkA11y(page);
  await choices.first().focus();
  await page.keyboard.press('ArrowDown');
  await expect(choices.last()).toBeChecked();
  await page.keyboard.press('Enter');
  await expect(panel).toBeHidden();
  expect(links).toEqual([{ author_id: 'OL2A' }]);
  await expect(page.getByText('Dati di Ada North importati da Open Library.')).toBeVisible();
  await expect(page.locator('#author-bio')).toHaveText(bio);
  await expect(page.locator('.portrait img')).toHaveAttribute('src', /v=photo/);
  await expect(page.locator('#bio-title')).toBeFocused();
  await expect(lookup(page)).toHaveCount(0);
  await checkA11y(page);
});

test('a failed photo transfer reports the problem and still imports the biography', async ({
  page
}) => {
  await signIn(page);
  const { provider } = await fakeAuthor(page);
  provider.photoFailed = true;
  await page.goto('/authors/1');
  await lookup(page).click();
  await dialog(page).getByRole('radio').last().click();
  await dialog(page).getByRole('button', { name: 'Usa questo autore' }).click();
  await expect(
    page.getByText('Dati di Ada North importati da Open Library. Impossibile aggiornare la foto.')
  ).toBeVisible();
  await expect(page.getByText(/Open Library non ne ha una/)).toHaveCount(0, withinToastLife);
  await checkA11y(page);
  await expect(page.locator('#author-bio')).toHaveText(bio);
});

test('the menu handles empty results, more results and a record without a photo', async ({
  page
}) => {
  await signIn(page);
  const { searches } = await fakeAuthor(page);
  await page.goto('/authors/1');
  await more(page).click();
  await expect(page.getByRole('menuitem')).toHaveText([
    'Cerca i metadati',
    'Modifica l’autore (nome, nome per l’ordine, foto)'
  ]);
  await action(page).click();
  const panel = dialog(page);
  const field = panel.getByRole('searchbox');
  await expect(field).toBeFocused();
  await field.fill('none');
  await field.press('Enter');
  await expect(panel.getByRole('status')).toContainText('Nessun autore trovato su Open Library');
  const use = panel.getByRole('button', { name: 'Usa questo autore' });
  await expect(use).toBeDisabled();
  await checkA11y(page);
  await field.fill('many');
  await panel.getByRole('button', { name: 'Cerca', exact: true }).click();
  await panel.getByRole('button', { name: 'Altri risultati' }).click();
  await expect(panel.getByRole('radio')).toHaveCount(11);
  expect(searches.at(-1)).toEqual({ q: 'many', page: 2 });
  await panel.getByRole('radio').first().click();
  await use.click();
  await expect(
    page.getByText(/Dati di Ada M. North importati da Open Library, senza foto/)
  ).toBeVisible();
  await expect(more(page)).toBeFocused();
  await expect(page.locator('#author-bio')).toHaveText(bio);
});

test('arrows focus playback before the named search on a card without a photo', async ({
  page
}) => {
  await signIn(page);
  await fakeAuthor(page);
  await longAuthors(page);
  await page.goto('/authors');
  const grid = page.getByRole('list', { name: 'Autori', exact: true });
  await grid.getByRole('link', { name: 'Ada A004' }).press('ArrowRight');
  await expect(grid.getByRole('button', { name: /^Inizia · Tales 5 · / })).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(grid.getByRole('button', { name: 'Cerca autore: Ada A005' })).toBeFocused();
  await checkA11y(page);
});

test('a portrait card opens the same search on a phone and returns focus to the author', async ({
  page
}) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await signIn(page);
  await fakeAuthor(page);
  await page.goto('/authors');
  const find = page.getByRole('button', { name: 'Cerca autore: A. North', exact: true });
  await find.click();
  const panel = dialog(page);
  await expect(panel.getByRole('searchbox')).toHaveValue('Ada North');
  await panel.getByRole('radio').last().click();
  expect(
    await panel.locator('.dialog-body').evaluate((el) => el.scrollWidth - el.clientWidth)
  ).toBe(0);
  await checkA11y(page);
  await panel.getByRole('button', { name: 'Usa questo autore' }).click();
  await expect(page.getByRole('link', { name: 'A. North' })).toBeFocused();
  await expect(find).toHaveCount(0);
  await expect(page.locator('main img').first()).toHaveAttribute('src', /v=photo/);
});

test.describe('provider errors', () => {
  test.use({ expectedErrors: [/status of (502|409|429)/] });
  test('retry and service switch during search', async ({ page }) => {
    await signIn(page);
    await fakeAuthor(page);
    await page.route(
      searchRoute,
      (route) =>
        route.fulfill({ status: 502, json: { error: { code: 'openlibrary_unreachable' } } }),
      { times: 1 }
    );
    await page.goto('/authors/1');
    await lookup(page).click();
    const panel = dialog(page);
    await expect(panel.getByRole('alert')).toContainText('Open Library non risponde');
    await checkA11y(page);
    await panel.getByRole('button', { name: 'Riprova' }).click();
    await expect(panel.getByRole('radio')).toHaveCount(2);
    await page.route(
      searchRoute,
      (route) =>
        route.fulfill({
          status: 429,
          headers: { 'retry-after': '42' },
          json: { error: { code: 'limited' } }
        }),
      { times: 1 }
    );
    await panel.getByRole('searchbox').press('Enter');
    await expect(panel.getByRole('alert')).toContainText('Riprova tra 42 s.');
    await page.route(
      searchRoute,
      (route) => route.fulfill({ status: 409, json: { error: { code: 'openlibrary_disabled' } } }),
      { times: 1 }
    );
    await panel.getByRole('button', { name: 'Riprova' }).click();
    await expect(panel).toBeHidden();
    await expect(page.getByText('Open Library è spento nelle impostazioni.')).toBeVisible();
  });
});

for (const enabled of [false, true]) {
  test(
    'no author search without ' + (enabled ? 'permission' : 'the provider'),
    async ({ page }) => {
      await newUser(page, 'author-permissions', enabled ? 'user' : 'admin');
      const { searches } = await fakeAuthor(page, enabled);
      await page.goto('/authors');
      const link = page.getByRole('link', { name: 'A. North' });
      await expect(link).toBeVisible();
      await expect(page.getByRole('button', { name: 'Cerca autore' })).toHaveCount(0);
      await link.click();
      await expect(page.getByText(/Foto, biografia e altre opere/)).toBeVisible();
      await expect(lookup(page)).toHaveCount(0);
      if (enabled) await expect(more(page)).toHaveCount(0);
      else {
        await more(page).click();
        await expect(page.getByRole('menu')).toBeVisible();
        await expect(action(page)).toHaveCount(0);
      }
      expect(searches).toHaveLength(0);
      await checkA11y(page);
    }
  );
}
