import type { Page } from '@playwright/test';
import { newUser } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { albumId } from './library';

// Texts of the library pages against the test server (tests/server.sh, synthlib edge), in Italian and
// English. "Inverno" is a compilation without ALBUMARTIST: its artist is "Various Artists". An album
// without a cover answers 404 to the head of its menu, and the browser reports it.
test.use({ expectedErrors: [/status of 404/] });

/** The page of the album `title`, signed in as a new user. */
async function openAlbum(page: Page, prefix: string, title: string) {
  await newUser(page, prefix);
  const id = await albumId(page, title);
  await page.goto(`/albums/${id}`);
  await expect(page.getByRole('heading', { level: 1, name: title })).toBeVisible();
  return page.getByRole('region', { name: title });
}

test.describe('in Italian', () => {
  test.use({ locale: 'it-IT' });

  test('the artist of a compilation is "Artisti vari"', async ({ page, browserName }) => {
    const hero = await openAlbum(page, `texts-various-it-${browserName}`, 'Inverno');
    await expect(hero.getByRole('link', { name: 'Artisti vari' })).toBeVisible();
    await checkA11y(page);
    await page.goto('/artists');
    // Sorted as "Various Artists", in a row that renders once it is near the screen.
    await page
      .getByRole('navigation', { name: 'Vai alla lettera' })
      .getByRole('button', { name: 'V', exact: true })
      .click();
    await expect(page.getByRole('link', { name: 'Artisti vari' }).first()).toBeVisible();
    await expect(page.getByText('Various Artists')).toHaveCount(0);
  });

  test('the artist of compilations counts their tracks', async ({ page, browserName }) => {
    await newUser(page, `texts-counts-it-${browserName}`);
    const answer = await page.request.get('/api/artists?limit=500');
    const { items } = (await answer.json()) as { items: { id: number; name: string }[] };
    const various = items.find((a) => a.name === 'Various Artists')!;
    await page.goto(`/artists/${various.id}`);
    await expect(page.getByRole('heading', { level: 1, name: 'Artisti vari' })).toBeVisible();
    // its tracks are those of its albums, by other artists.
    await expect(page.getByText(/^\d+ album · [1-9]\d* brani · /)).toBeVisible();
    await checkA11y(page);
  });

  test('a format of tracks that differ is "Misto"', async ({ page, browserName }) => {
    const hero = await openAlbum(page, `texts-format-it-${browserName}`, 'Ogni formato');
    await expect(hero.getByText('Misto', { exact: true })).toBeVisible();
    await expect(
      page.getByRole('region', { name: 'Dettagli' }).getByRole('definition').first()
    ).toHaveText('Misto');
  });
});

test('the artists sort accents with their letter, and the names without one first', async ({
  page,
  browserName
}) => {
  await newUser(page, `texts-sort-${browserName}`);
  const answer = await page.request.get('/api/artists?limit=500&sort=name');
  const { items } = (await answer.json()) as { items: { name: string }[] };
  const names = items.map((a) => a.name);
  const at = (name: string) => names.indexOf(name);
  // "Élodie Brûlé" under E, the names that start with no letter first, as the index.
  expect(at('Élodie Brûlé')).toBeGreaterThan(at('DJ Cometa'));
  expect(at('Élodie Brûlé')).toBeLessThan(at('Lago Nero'));
  expect(names.findIndex((n) => !/^[a-z]/i.test(n.normalize('NFKD')))).toBe(0);
});

test('in English the artist of a compilation is "Various Artists"', async ({
  page,
  browserName
}) => {
  const hero = await openAlbum(page, `texts-various-en-${browserName}`, 'Inverno');
  await expect(hero.getByRole('link', { name: 'Various Artists' })).toBeVisible();
});

test('in English a format of tracks that differ is "Mixed"', async ({ page, browserName }) => {
  const hero = await openAlbum(page, `texts-format-en-${browserName}`, 'Ogni formato');
  await expect(hero.getByText('Mixed', { exact: true })).toBeVisible();
  await expect(
    page.getByRole('region', { name: 'Details' }).getByRole('definition').first()
  ).toHaveText('Mixed');
  // The quality of a lossy track names its bit rate once.
  const quality = page.locator('li.row .quality');
  await expect(quality.first()).toBeVisible();
  const texts = await quality.allTextContents();
  expect(texts.filter((t) => /kbps/.test(t))).not.toHaveLength(0);
  for (const text of texts) expect(text).not.toMatch(/(\d[\d,.]* kbps).*\1/);
  await checkA11y(page);
});
