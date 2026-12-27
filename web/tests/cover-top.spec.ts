import type { Page } from '@playwright/test';
import { newUser } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { albumId, tracksWithoutCovers } from './library';

// The head of the album and playlist pages against the test server (tests/server.sh): the cover stays at the
// top, beside the title, whatever the width of the window: at 801 px, the narrowest with the sidebar, the page has
// less room than at 640 px. A smart playlist has the longer column of text, the other playlist one shorter than its
// cover. An album without a cover answers 404, and the browser reports it.
test.use({ expectedErrors: [/status of 404/] });

const headers = { 'sec-fetch-site': 'same-origin' };

/** Where the cover is, against the block that starts with the kind of the page and its title. */
async function place(page: Page) {
  const title = (await page.getByRole('heading', { level: 1 }).locator('..').boundingBox())!;
  const cover = (await page.getByRole('main').locator('.cover').first().boundingBox())!;
  return {
    beside: cover.x + cover.width <= title.x,
    above: cover.y + cover.height <= title.y,
    offset: Math.round(cover.y - title.y)
  };
}

async function checkPage(page: Page, path: string, title: string) {
  await page.goto(path);
  await expect(page.getByRole('heading', { level: 1, name: title })).toBeVisible();
  for (const width of [1440, 1024, 960, 834, 801, 800, 640]) {
    await page.setViewportSize({ width, height: 900 });
    await expect
      .poll(() => place(page), { message: `${title} at ${width} px` })
      .toEqual({ beside: true, above: false, offset: 0 });
  }
  await checkA11y(page);
  // On a phone the cover stays above the title.
  await page.setViewportSize({ width: 390, height: 844 });
  await expect.poll(() => place(page)).toMatchObject({ beside: false, above: true });
}

test('the cover of an album stays beside the title', async ({ page, browserName }) => {
  await newUser(page, `cover-album-${browserName}`);
  await checkPage(page, `/albums/${await albumId(page, 'Due rive')}`, 'Due rive');
});

test('a long word in the title of an album stays on one line', async ({ page, browserName }) => {
  await newUser(page, `cover-word-${browserName}`);
  const id = await albumId(page, 'Due rive');
  await page.route(`**/api/albums/${id}`, async (route) => {
    const response = await route.fetch();
    await route.fulfill({ response, json: { ...(await response.json()), title: 'Communication' } });
  });
  await page.goto(`/albums/${id}`);
  const title = page.getByRole('heading', { level: 1, name: 'Communication' });
  await expect(title).toBeVisible();
  const lines = () =>
    title.evaluate((h1) =>
      Math.round(h1.clientHeight / parseFloat(getComputedStyle(h1).lineHeight))
    );
  for (const width of [1440, 1083, 1024, 960, 834, 801, 800, 640, 390]) {
    await page.setViewportSize({ width, height: 900 });
    await expect.poll(lines, { message: `${width} px` }).toBe(1);
  }
  await checkA11y(page);
});

test('the cover of a playlist stays beside the title', async ({ page, browserName }) => {
  await newUser(page, `cover-playlist-${browserName}`);
  const [track] = await tracksWithoutCovers(page, 1);
  const rules = [{ field: 'rating', op: 'gte', value: 4 }];
  const create = async (data: object) => {
    const made = await page.request.post('/api/playlists', { data, headers });
    expect(made.status()).toBe(201);
    return ((await made.json()) as { id: number }).id;
  };
  const manual = await create({ name: 'Domenica lenta' });
  const added = await page.request.post(`/api/playlists/${manual}/tracks`, {
    data: { tracks: [track.id] },
    headers
  });
  expect(added.ok()).toBe(true);
  await checkPage(page, `/playlists/${manual}`, 'Domenica lenta');
  const smart = await create({
    name: 'Le migliori',
    smart: { v: 1, match: 'all', rules, order: 'rating', limit: null }
  });
  await checkPage(page, `/playlists/${smart}`, 'Le migliori');
});
