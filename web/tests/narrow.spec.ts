import type { Page } from '@playwright/test';
import { newUser } from './accounts';
import { checkA11y, expect, homeHeading, signIn, test } from './fixtures';
import { catalog } from './radio';
import { routes } from './routes';

// The app on a phone: no page scrolls sideways, down to 320 px (the first iPhone SE).
// The albums of the edge library have no cover: some pages get 404 from GET /api/images/album/{id}.
// A request that the next page of the sweep cuts short is let through by quietConsole (fixtures.ts).
test.use({ locale: 'it-IT', expectedErrors: [/status of 404/] });

/** How far the page reaches past the right edge of the window, in px: 0 or less when it fits. */
function overflow(page: Page): Promise<number> {
  return page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
}

/** The elements of `selector` that end past the right edge of the window or of their `box`. */
function outside(page: Page, selector: string, box?: string): Promise<string[]> {
  return page.evaluate(
    ([selector, box]) =>
      [...document.querySelectorAll(selector)]
        .filter((el) => {
          const right = el.getBoundingClientRect().right;
          const limit = box ? el.closest(box)!.getBoundingClientRect().right : window.innerWidth;
          return el.getBoundingClientRect().left < 0 || right > limit + 0.5;
        })
        .map((el) => el.textContent || el.getAttribute('aria-label') || el.tagName),
    [selector, box] as const
  );
}

for (const [width, height] of [
  [320, 568],
  [390, 844]
]) {
  test.describe(`at ${width}x${height}`, () => {
    test.use({ viewport: { width, height } });

    test('no page scrolls sideways', async ({ page, browserName }) => {
      test.setTimeout(120_000);
      // An admin of its own: the sessions of the shared one fill /users and /profile (routes.spec.ts).
      await newUser(page, `stretto-${width}-${browserName}`, 'admin');
      for (const [path, title, heading] of routes) {
        await page.goto(path);
        const name = heading ?? title;
        await expect(page.getByRole('heading', { level: 1, name, exact: true })).toBeVisible();
        // The data of the page, not only its heading: a grid renders once its query answers.
        await expect(page.locator('[aria-busy="true"]')).toHaveCount(0);
        expect(await overflow(page), path).toBeLessThanOrEqual(0);
      }
    });
  });
}

test.describe('at 320 px', () => {
  test.use({ viewport: { width: 320, height: 568 } });

  test('the sort and the view of Artists fit, each button whole on screen', async ({ page }) => {
    await signIn(page);
    await page.goto('/artists');
    const view = page.getByRole('group', { name: 'Vista' });
    await expect(view.getByRole('button')).toHaveCount(2);
    await expect(page.getByRole('combobox', { name: /^Ordina gli artisti/ })).toBeInViewport({
      ratio: 1
    });
    expect(await outside(page, '[role="group"] button')).toEqual([]);
    expect(await overflow(page)).toBeLessThanOrEqual(0);
    await checkA11y(page);
  });

  test('the station grids of Radio fit, with the catalog and with a search', async ({
    page,
    browserName
  }) => {
    await newUser(page, `griglie-radio-${browserName}`);
    await catalog(page);
    await page.goto('/radio');
    const fresh = page.getByRole('region', { name: '6 stazioni nel mondo' });
    await expect(fresh.getByRole('listitem').first()).toBeVisible();
    expect(await overflow(page)).toBeLessThanOrEqual(0);
    await page.getByRole('searchbox', { name: 'Cerca un luogo o una stazione' }).fill('rom');
    const results = page.getByRole('region', { name: 'Risultati per “rom”' });
    await expect(results.getByRole('list', { name: 'Stazioni trovate' })).toContainText(
      'Roma Jazz'
    );
    expect(await overflow(page)).toBeLessThanOrEqual(0);
  });

  test('the collaborations of an artist fit', async ({ page, browserName }) => {
    // Lena Varo has collaborations in the edge library (artists.spec.ts).
    await newUser(page, `griglie-artista-${browserName}`);
    const answer = await page.request.get('/api/artists?limit=500');
    const items = ((await answer.json()) as { items: { id: number; name: string }[] }).items;
    await page.goto(`/artists/${items.find((a) => a.name === 'Lena Varo')!.id}`);
    const collabs = page.getByRole('region', { name: 'Collaborazioni' });
    await expect(collabs.getByRole('listitem').first()).toBeVisible();
    expect(await overflow(page)).toBeLessThanOrEqual(0);
  });

  test('the service cards stack and their text fits', async ({ page }) => {
    await signIn(page);
    await page.goto('/settings/services');
    const section = page.getByRole('region', { name: 'Monitoraggio' });
    const cards = section.getByRole('article');
    await expect(cards.first()).toHaveAccessibleName('Authentik (OIDC)');
    await expect(cards.last()).toContainText('1 variabile (+3 facoltative)');
    const first = (await cards.first().boundingBox())!;
    expect((await cards.nth(1).boundingBox())!.y).toBeGreaterThan(first.y + first.height);
    expect(await outside(page, 'article footer', 'article')).toEqual([]);
    expect(await overflow(page)).toBeLessThanOrEqual(0);
    await checkA11y(page);
  });

  test('a long name with no space wraps in the greeting of the Home', async ({
    page,
    browserName
  }) => {
    await newUser(page, `saluto-${browserName}`);
    const name = 'Massimilianoalessandrogiorgi';
    const saved = await page.request.put('/api/me/profile', {
      data: { display_name: name, email: null },
      headers: { 'sec-fetch-site': 'same-origin' }
    });
    expect(saved.status()).toBe(200);
    await page.goto('/');
    await expect(page.getByRole('heading', { level: 1, name: homeHeading })).toContainText(name);
    expect(await outside(page, 'h1 .name')).toEqual([]);
    expect(await overflow(page)).toBeLessThanOrEqual(0);
    await checkA11y(page);
  });
});

/** A display name of 59 characters with no space, as seen in a real install. */
const longName = 'Massimilianoalessandrogiorgiodellagherardescabuonaventurini';

for (const [width, height] of [
  [320, 568],
  [390, 844],
  [1440, 900]
]) {
  test.describe(`/users at ${width}x${height}`, () => {
    test.use({ viewport: { width, height } });

    test('a long name with no space wraps, on the selected card and in its detail', async ({
      page,
      browserName
    }) => {
      await newUser(page, `utenti-nome-${width}-${browserName}`, 'admin');
      const saved = await page.request.put('/api/me/profile', {
        data: { display_name: longName, email: null },
        headers: { 'sec-fetch-site': 'same-origin' }
      });
      expect(saved.status()).toBe(200);
      // /users opens the card of the admin itself, who is online.
      await page.goto('/settings/users');
      await expect(page.getByRole('heading', { level: 2, name: longName })).toBeVisible();
      const row = page
        .getByRole('list', { name: 'Elenco utenti' })
        .getByRole('button', { pressed: true })
        .filter({ hasText: longName })
        // The admin of a test at another width can be online with the same name.
        .first();
      await expect(row).toContainText('Connesso ora');
      // The name ends before the state starts: it does not cover it.
      const name = (await row.locator('.name').boundingBox())!;
      const state = (await row.locator('.state').boundingBox())!;
      expect(name.y + name.height).toBeLessThanOrEqual(state.y + 0.5);
      expect(await outside(page, '.card h2', '.card')).toEqual([]);
      expect(await overflow(page)).toBeLessThanOrEqual(0);
      await checkA11y(page);
    });

    test('a long name with no space wraps in "Elimina" and in its confirmation', async ({
      page,
      browserName
    }) => {
      // Another name of the same length: the test above looks for its own among the users online.
      const other = 'Bartolomeoalessandrogiorgiodellagherardescabuonaventurinixx';
      const user = await newUser(page, `utenti-elimina-${width}-${browserName}`);
      const saved = await page.request.put('/api/me/profile', {
        data: { display_name: other, email: null },
        headers: { 'sec-fetch-site': 'same-origin' }
      });
      expect(saved.status()).toBe(200);
      await newUser(page, `utenti-gestore-${width}-${browserName}`, 'admin');
      await page.goto('/settings/users');
      await page.getByLabel('Cerca utente').fill(user);
      // The live activity above the results can move a row during a pointer click.
      const results = page.getByRole('list', { name: 'Elenco utenti' });
      await expect(results.getByRole('button')).toHaveCount(2);
      await results.getByRole('button', { name: new RegExp(other) }).press('Enter');
      await expect(page.getByRole('heading', { level: 2, name: other })).toBeVisible();
      const remove = page.getByRole('button', { name: `Elimina ${other}` });
      await expect(remove).toBeVisible();
      expect(await outside(page, '.delete-user', '.card')).toEqual([]);
      expect(await overflow(page)).toBeLessThanOrEqual(0);
      await remove.click();
      const dialog = page.getByRole('dialog', { name: `Eliminare ${other}?` });
      await expect(dialog).toBeVisible();
      expect(await outside(page, '.dialog-title', '.dialog')).toEqual([]);
      const box = (await dialog.boundingBox())!;
      for (const button of [
        dialog.getByRole('button', { name: 'Annulla' }),
        dialog.getByRole('button', { name: 'Elimina utente' })
      ]) {
        const b = (await button.boundingBox())!;
        expect(b.x).toBeGreaterThanOrEqual(box.x);
        expect(b.y + b.height).toBeLessThanOrEqual(Math.min(box.y + box.height, height));
      }
      expect(await overflow(page)).toBeLessThanOrEqual(0);
      await checkA11y(page);
      await page.keyboard.press('Escape');
      await expect(dialog).toBeHidden();
    });
  });
}

test('library cards stack and the tabs scroll on a phone', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await signIn(page);
  await page.goto('/settings/configuration');
  const library = page.getByRole('region', { name: 'Libreria', exact: true });
  const backup = page.getByRole('region', { name: 'Backup' });
  await expect(backup).toBeVisible();
  const first = (await library.boundingBox())!;
  expect((await backup.boundingBox())!.y).toBeGreaterThan(first.y + first.height);
  expect(await page.getByRole('tablist').evaluate((bar) => bar.scrollWidth > bar.clientWidth)).toBe(
    true
  );
  await page.getByRole('button', { name: 'Dettagli del server' }).click();
  await expect(page.getByText('Spazio usato')).toBeVisible();
  expect(await overflow(page)).toBeLessThanOrEqual(0);
  await checkA11y(page);
});

test('a direct link keeps the last tab visible after the user count loads', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await signIn(page);
  await page.goto('/settings/services');
  await expect(page.getByRole('tab', { name: /^Utenti \d+$/ })).toBeVisible();
  await page.evaluate(() => document.fonts.ready);
  await expect(page.getByRole('tab', { selected: true })).toBeInViewport({ ratio: 1 });
  await checkA11y(page);
});
