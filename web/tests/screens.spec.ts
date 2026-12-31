import type { Page } from '@playwright/test';
import { listener, newUser, saveQueue } from './accounts';
import { checkA11y, expect, signIn, test } from './fixtures';
import { albumId } from './library';

// The pages on a phone (390 × 844), a tablet and a desktop against the test server (tests/server.sh):
// they fit the width of the screen, so nothing scrolls sideways and every control can be reached.
// The albums of the edge library have no cover: the Tracks page gets 404 from GET /api/images/album/{id}.
test.use({
  locale: 'it-IT',
  viewport: { width: 390, height: 844 },
  expectedErrors: [/status of 404/]
});

/** How far the page scrolls sideways: 0 when it fits the window. */
const overflow = (page: Page) =>
  page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);

/**
 * The tracks of the album "Due rive" fit the page: no sideways scroll, and the stars, the heart and the
 * menu of a track and "Scegli le colonne" are on screen whole.
 */
async function albumTracksFit(page: Page) {
  await signIn(page);
  await page.goto(`/albums/${await albumId(page, 'Due rive')}`);
  const tracks = page.getByRole('region', { name: 'Brani' });
  const row = tracks.getByRole('listitem').first();
  await expect(row).toBeVisible();
  expect(await overflow(page)).toBe(0);
  for (const control of [
    tracks.getByRole('button', { name: 'Scegli le colonne' }),
    row.getByRole('button', { name: /^5 stelle/ }),
    row.getByRole('button', { name: /^Aggiungi ai preferiti/ }),
    row.getByRole('button', { name: /^Altre azioni per/ })
  ]) {
    // In the middle: a control at the edge of the window may stay a fraction of a pixel out.
    await control.evaluate((el) => el.scrollIntoView({ block: 'center' }));
    await expect(control).toBeInViewport({ ratio: 1 });
  }
  await checkA11y(page);
}

test('the top bar fits a phone, and its island plays and opens the player', async ({
  page,
  browserName
}) => {
  await saveQueue(page, await listener(page, `screens-${browserName}`, browserName));
  const top = page.getByRole('banner');
  const opener = top.getByRole('button', { name: /^Apri il player/ });
  for (const path of ['/', '/albums', '/settings/preferences']) {
    await page.goto(path);
    await expect(opener).toBeInViewport({ ratio: 1 });
    expect(await overflow(page)).toBe(0);
  }
  // No keys to press on a phone: no "Ctrl K" in the search.
  await expect(top.locator('kbd')).toBeHidden();
  await expect(top.getByRole('button', { name: 'Riproduci', exact: true })).toBeInViewport();

  await opener.click();
  const full = page.getByRole('region', { name: 'Player' });
  await expect(full).toBeInViewport({ ratio: 1 });
  await checkA11y(page);
  await full.getByRole('button', { name: 'Riduci il player' }).click();

  // The drawer shows its user button whole: the user menu opens there.
  await top.getByRole('button', { name: 'Apri il menu' }).click();
  const drawer = page.getByRole('dialog', { name: 'Navigazione principale' });
  const user = drawer.getByRole('button', { name: /screens-/ });
  await expect(user).toBeInViewport({ ratio: 1 });
  await user.click();
  await expect(page.getByRole('menuitem')).toHaveText([
    'Profilo',
    'Preferenze',
    'Diagnostica riproduzione',
    'Esci'
  ]);
  await expect(page.getByRole('menuitem', { name: 'Esci' })).toBeInViewport({ ratio: 1 });
  await page.getByRole('menuitem', { name: 'Diagnostica riproduzione' }).click();
  await expect(drawer).toBeHidden();
  await page.getByRole('button', { name: 'Avvia diagnostica' }).click();
  const status = top.getByRole('button', { name: 'Diagnostica attiva' });
  await expect(status).toBeInViewport({ ratio: 1 });
  await expect(opener).toBeInViewport({ ratio: 1 });
  expect(await overflow(page)).toBe(0);
  const activityIcon = await status.locator('svg path').first().getAttribute('d');
  expect(activityIcon).toBeTruthy();
  await status.click();
  await page.getByRole('button', { name: 'Ferma diagnostica' }).click();
  await expect(page.getByRole('button', { name: 'Scarica rapporto' })).toBeInViewport({ ratio: 1 });
  await checkA11y(page);
  await page.keyboard.press('Escape');
  const ready = top.getByRole('button', { name: 'Rapporto pronto' });
  await expect(ready).toBeInViewport({ ratio: 1 });
  await expect(ready.locator('svg')).toBeVisible();
  expect(await ready.locator('svg path').first().getAttribute('d')).not.toBe(activityIcon);
  await ready.click();
  await page.getByRole('button', { name: 'Scarta rapporto' }).click();
  await expect(ready).toBeHidden();
});

test('the three sizes of the covers differ on a phone, and the letter index is there', async ({
  page,
  browserName
}) => {
  // The size of the covers is a preference: a user of its own.
  await newUser(page, `screens-covers-${browserName}`);
  await page.goto('/albums');
  const cover = page.getByRole('list', { name: 'Album' }).getByRole('listitem').first();
  let last = 0;
  for (const size of ['Copertine piccole', 'Copertine medie', 'Copertine grandi']) {
    await page.getByRole('button', { name: size }).click();
    await expect
      .poll(async () => (await cover.boundingBox())?.width ?? 0)
      .toBeGreaterThan(last + 40);
    last = (await cover.boundingBox())!.width;
  }
  expect(await overflow(page)).toBe(0);
  const index = page.getByRole('navigation', { name: 'Indice alfabetico' });
  await expect(index).toBeVisible();
  await index.getByRole('button').last().click();
  await expect(page.getByRole('list', { name: 'Album' }).locator(':focus')).toHaveCount(1);
  await checkA11y(page);
});

test('the cells of the rhythm map stay squares on a phone', async ({ page }) => {
  await signIn(page);
  await page.goto('/');
  const map = page.getByRole('img', { name: 'Mappa di calore degli ascolti per giorno e ora' });
  const cell = map.locator('.cell').first();
  await expect(cell).toBeVisible();
  // The radius of each corner is at most a quarter of the side, as on the squares of the legend.
  const { side, radius } = await cell.evaluate((el) => {
    const width = el.getBoundingClientRect().width;
    const corner = getComputedStyle(el).borderTopLeftRadius;
    const value = parseFloat(corner);
    return { side: width, radius: corner.endsWith('%') ? (value / 100) * width : value };
  });
  expect(side).toBeLessThan(16);
  expect(radius).toBeLessThanOrEqual(side / 4 + 0.01);
  expect(await overflow(page)).toBe(0);
  await checkA11y(page);
});

for (const [screen, viewport] of [
  ['phone', { width: 390, height: 844 }],
  ['tablet', { width: 820, height: 1180 }]
] as const) {
  test.describe(`on a ${screen}`, () => {
    test.use({ viewport });

    test('the Tracks page shows title, artist and checkboxes, and hides the columns that do not fit', async ({
      page
    }) => {
      await signIn(page);
      await page.goto('/tracks');
      const table = page.getByRole('table', { name: 'Brani' });
      const row = table.getByRole('row').nth(1);
      await expect(row).toBeVisible();
      expect(await overflow(page)).toBe(0);
      const right = (await table.boundingBox())!;
      for (const header of await table.getByRole('columnheader').all()) {
        const box = (await header.boundingBox())!;
        expect(box.x + box.width).toBeLessThanOrEqual(right.x + right.width + 1);
      }
      // A title, and the artist under it, can be read; a classic scrollbar takes 15 px of a phone.
      const title = row
        .getByRole('cell')
        .filter({ has: page.getByRole('link') })
        .first();
      expect((await title.boundingBox())!.width).toBeGreaterThan(80);
      // Sorted by artist at first: a click turns the order.
      await table.getByRole('button', { name: 'Ordina per artista, dalla Z alla A' }).click();
      await expect(
        table.getByRole('button', { name: 'Ordina per artista, dalla A alla Z' })
      ).toBeVisible();
      // No keys on a touch screen: the checkboxes select several tracks, and all of them.
      const all = table.getByRole('checkbox', { name: /^Seleziona i [\d.]+ brani mostrati$/ });
      await expect(all).toBeInViewport({ ratio: 1 });
      const boxes = table.getByRole('checkbox', { name: /^Seleziona (?!i [\d.]+ brani)/ });
      await boxes.nth(0).click();
      await boxes.nth(1).click();
      await expect(table.getByRole('checkbox', { checked: true })).toHaveCount(2);
      await all.click();
      const none = table.getByRole('checkbox', { name: 'Deseleziona i brani mostrati' });
      await expect(none).toBeVisible();
      await checkA11y(page);
    });

    test('the tracks of an album fit, with the stars, the heart and the menu', async ({ page }) => {
      await albumTracksFit(page);
    });

    test('the lists of albums and artists fit, and pass axe', async ({ page }) => {
      await signIn(page);
      await page.goto('/albums?view=list');
      await expect(
        page.getByRole('table', { name: 'Album' }).getByRole('row').nth(1)
      ).toBeVisible();
      expect(await overflow(page)).toBe(0);
      await checkA11y(page);
      // The address, not the button: the button saves the view in the admin's preferences.
      await page.goto('/artists?view=list');
      const artists = page.getByRole('table', { name: 'Artisti' });
      await expect(artists.getByRole('row').nth(1)).toBeVisible();
      await expect(artists.getByRole('columnheader', { name: 'Immagine' })).toBeAttached();
      expect(await overflow(page)).toBe(0);
      await checkA11y(page);
    });
  });
}

test.describe('on a tablet held sideways', () => {
  test.use({ viewport: { width: 1024, height: 768 } });

  test('the tiles of the Home stack in one column', async ({ page }) => {
    await signIn(page);
    await page.goto('/');
    const featured = page.getByRole('region', { name: 'Album in evidenza' });
    const rhythm = page.getByRole('region', { name: 'Il tuo ritmo di ascolto' });
    await expect(rhythm).toBeVisible();
    const [a, b] = [(await featured.boundingBox())!, (await rhythm.boundingBox())!];
    expect(b.y).toBeGreaterThanOrEqual(a.y + a.height);
    expect(Math.round(b.width)).toBe(Math.round(a.width));
    expect(await overflow(page)).toBe(0);
  });
});

test.describe('on a desktop', () => {
  test.use({ viewport: { width: 1440, height: 900 } });

  test('the tracks of an album fit, with the button of the columns', async ({ page }) => {
    await albumTracksFit(page);
  });

  test('the full player stays in the window while the page scrolls', async ({
    page,
    browserName
  }) => {
    await saveQueue(page, await listener(page, `screens-${browserName}`, browserName));
    await page.goto('/settings/preferences');
    // A page longer than the window, whatever the library holds.
    await page.locator('#main').evaluate((main) => (main.style.minHeight = '3000px'));
    await page.getByRole('button', { name: /^Apri il player/ }).click();
    const full = page.getByRole('region', { name: 'Player' });
    await expect(full).toBeInViewport({ ratio: 1 });
    await page.mouse.move(400, 600);
    await page.mouse.wheel(0, 600);
    await expect.poll(() => page.evaluate(() => window.scrollY)).toBeGreaterThan(0);
    await expect(full).toBeInViewport({ ratio: 1 });
  });
});
