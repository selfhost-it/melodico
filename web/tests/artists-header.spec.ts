import type { Page } from '@playwright/test';
import { newUser } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { hold, longArtists } from './long-lists';

// The Artists page has the bar of the Albums page (compact-header.spec.ts), with its own numbers, genres
// and controls.
test.use({ locale: 'it-IT', viewport: { width: 1440, height: 900 } });

const column = (page: Page) => page.locator('.content');
const bar = (page: Page) => page.locator('.list-page > .bar');
const facts = '624 artisti · 5 con immagine · 624 album · 6.240 brani';
const view = (page: Page) => page.getByRole('group', { name: 'Vista' });

async function open(page: Page, browserName: string, path = '/artists') {
  await newUser(page, `artists-bar-${browserName}`);
  await longArtists(page);
  await page.goto(path);
  await expect(page.locator('[data-index="0"]').first()).toBeVisible();
}

const scrollTo = (page: Page, top: number) =>
  column(page).evaluate((el, top) => void (el.scrollTop = top), top);

/** How far the window scrolls, and how far the column scrolls sideways: never. */
const stray = (page: Page) =>
  column(page).evaluate((el) => [
    document.scrollingElement!.scrollHeight - window.innerHeight,
    el.scrollWidth - el.clientWidth
  ]);

for (const list of ['grid', 'list']) {
  test(`the bar turns compact with the genre as a chip, view ${list}`, async ({
    page,
    browserName
  }) => {
    await open(page, browserName, `/artists?view=${list}`);
    const genres = page.getByRole('group', { name: 'Filtra per genere' });
    await genres.getByRole('button', { name: /^Jazz/ }).click();
    await expect(page.getByText('52 artisti', { exact: true })).toBeVisible();
    await expect(page.getByText(facts)).toBeHidden();

    await scrollTo(page, 1500);
    await expect(page.getByText(facts)).toBeVisible();
    await expect(genres).not.toBeInViewport();
    await expect(page.getByRole('group', { name: 'Ordina gli artisti' })).toBeInViewport();
    await expect(view(page)).toBeInViewport({ ratio: 1 });
    const topbar = (await page.getByRole('banner').boundingBox())!;
    expect((await bar(page).boundingBox())!.y).toBeCloseTo(topbar.y + topbar.height, 0);
    expect(await stray(page)).toEqual([0, 0]);
    await checkA11y(page);

    await page.getByRole('button', { name: 'Rimuovi il filtro di genere Jazz' }).click();
    await expect(page).not.toHaveURL(/genre=/);
    await expect(page.getByText('624 artisti', { exact: true })).toBeAttached();

    // A letter goes to its first artist, below the bar.
    await page
      .getByRole('navigation', { name: 'Vai alla lettera' })
      .getByRole('button', { name: 'T', exact: true })
      .click();
    const focused = page.locator('[data-index]:focus-within');
    await expect(focused).toHaveAttribute('data-index', String(19 * 24));
    const [row, top] = [(await focused.boundingBox())!, (await bar(page).boundingBox())!];
    expect(row.y).toBeGreaterThanOrEqual(top.y + top.height - 1);

    // At the end of the page the index is still whole below the bar.
    await scrollTo(page, 1e6);
    await expect(page.locator('[data-index="623"]')).toBeInViewport({ ratio: 1 });
    const index = page.getByRole('navigation', { name: 'Vai alla lettera' });
    expect((await index.boundingBox())!.y).toBeGreaterThanOrEqual(top.y + top.height - 1);

    await scrollTo(page, 0);
    await expect(page.getByText(facts)).toBeHidden();
    await expect(genres).toBeInViewport();
  });
}

test('a new sort keeps the bar with its numbers and the genre', async ({ page, browserName }) => {
  await open(page, browserName, '/artists?genre=Jazz');
  const answer = await hold(page, '**/api/artists?*sort=plays*');
  await scrollTo(page, 1500);
  const remove = page.getByRole('button', { name: 'Rimuovi il filtro di genere Jazz' });
  await expect(remove).toBeInViewport({ ratio: 1 });
  await page.getByRole('button', { name: 'Più ascoltati' }).click();

  // While it loads, and once the artists have come.
  const loading = page.locator('.list-page [aria-busy="true"]');
  const sorted = page.getByRole('heading', { name: 'Per ascolti' });
  for (const start of [loading, sorted]) {
    await expect(start).toBeInViewport({ ratio: 0.9 });
    const [box, top] = [(await start.boundingBox())!, (await bar(page).boundingBox())!];
    expect(box.y).toBeGreaterThanOrEqual(top.y + top.height - 1);
    await expect(page.getByText(facts)).toBeVisible();
    await expect(remove).toBeInViewport({ ratio: 1 });
    answer();
  }
  // The genres have not come back below the bar, which would be whole again.
  const genres = (await page.getByRole('group', { name: 'Filtra per genere' }).boundingBox())!;
  const top = (await bar(page).boundingBox())!;
  expect(genres.y + genres.height).toBeLessThanOrEqual(top.y + top.height);
});

test('Artists opens at its top after a scroll through Albums', async ({ page, browserName }) => {
  await open(page, browserName, '/albums');
  await scrollTo(page, 3000);
  await page.getByRole('link', { name: 'Artisti', exact: true }).click();
  await expect(page.getByRole('heading', { level: 1, name: 'Artisti' })).toBeInViewport();
  await expect(page.locator('[data-index="0"]').first()).toBeVisible();
  expect(await column(page).evaluate((el) => el.scrollTop)).toBe(0);
});

test.describe('on a phone', () => {
  test.use({ viewport: { width: 390, height: 844 } });

  test('the bar takes two rows, and one button sorts', async ({ page, browserName }) => {
    await open(page, browserName);
    await scrollTo(page, 2000);
    await expect(page.getByText(facts)).toBeVisible();
    const { height } = (await bar(page).boundingBox())!;
    expect(height).toBeLessThanOrEqual(120);
    await expect(view(page)).toBeInViewport({ ratio: 1 });
    const index = page.getByRole('navigation', { name: 'Vai alla lettera' });
    await expect(index).toBeInViewport({ ratio: 1 });
    expect(await stray(page)).toEqual([0, 0]);
    await checkA11y(page);

    await page.getByRole('combobox', { name: /^Ordina gli artisti/ }).click();
    await page.getByRole('option', { name: 'Più ascoltati' }).click();
    await expect(page).toHaveURL(/sort=plays/);
    await expect(index).toHaveCount(0);
  });
});
