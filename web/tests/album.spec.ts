import type { Page } from '@playwright/test';
import { mute, newUser } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { albumId } from './library';

// The album page against the test server (tests/server.sh). "Due rive" of
// "Lago Nero" has two discs of two tracks (synthlib, edge). Each test has a user of its own: ratings,
// favorites and disabled tracks are per user.

/** The page of "Due rive", signed in as a new user with `role`. Returns the id of the album. */
async function open(
  page: Page,
  browserName: string,
  role: 'user' | 'listener' = 'user'
): Promise<number> {
  await newUser(page, `album-${role}-${browserName}`, role);
  await mute(page, browserName === 'firefox');
  const id = await albumId(page, 'Due rive');
  await page.goto(`/albums/${id}`);
  await expect(page.getByRole('heading', { level: 1, name: 'Due rive' })).toBeVisible();
  return id;
}

const hero = (page: Page) => page.getByRole('region', { name: 'Due rive' });
const details = (page: Page) => page.getByRole('region', { name: 'Details' });

test('the header and the details of a multi-disc album', async ({ page, browserName }) => {
  const id = await open(page, browserName);
  await expect(page).toHaveTitle('Due rive – melodico');
  await expect(hero(page).getByText('Album · Folk')).toBeVisible();
  await expect(hero(page).getByRole('link', { name: 'Lago Nero' })).toHaveAttribute(
    'href',
    /\/artists\/\d+$/
  );
  await expect(hero(page).getByText('2019')).toBeVisible();
  // The synthetic tracks are short: under half a minute the length reads in seconds.
  await expect(hero(page).getByText(/^4 tracks, \d+ (min|sec)$/)).toBeVisible();
  await expect(hero(page).getByRole('group', { name: 'Album rating' })).toBeVisible();
  await expect(hero(page).getByText('0 of 4 tracks rated')).toBeVisible();
  await expect(details(page).getByRole('definition')).toHaveText([
    /\S/,
    /^\d+ (min|sec)$/,
    '0 of 4',
    '–',
    'Lago Nero/2019 – Due rive'
  ]);
  await checkA11y(page);

  // "Play" replaces the queue with the album, by disc and number; the player saves it.
  const saved = page.waitForRequest(
    (r) => r.url().endsWith('/api/me/queue') && r.method() === 'PUT'
  );
  await hero(page).getByRole('button', { name: 'Play', exact: true }).click();
  const queue = (await saved).postDataJSON() as { track_ids: number[] };
  const answer = await page.request.get(`/api/albums/${id}`);
  const { discs } = (await answer.json()) as { discs: { tracks: { id: number }[] }[] };
  expect(queue.track_ids).toEqual(discs.flatMap((d) => d.tracks.map((t) => t.id)));

  await hero(page).getByRole('button', { name: 'Add Due rive to favorites' }).click();
  await expect(
    hero(page).getByRole('button', { name: 'Remove Due rive from favorites' })
  ).toHaveAttribute('aria-pressed', 'true');
  await hero(page).getByRole('button', { name: 'More actions for Due rive' }).click();
  await expect(page.getByRole('menu', { name: 'Actions for Due rive' })).toBeVisible();
  await expect(page.getByRole('menuitem', { name: 'Download' })).toBeVisible();
});

test('a listener sees no ratings and no favorites', async ({ page, browserName }) => {
  await open(page, browserName, 'listener');
  await expect(hero(page).getByRole('button', { name: 'Play', exact: true })).toBeVisible();
  await expect(hero(page).getByRole('group', { name: 'Album rating' })).toHaveCount(0);
  await expect(page.getByRole('button', { name: /favorites/ })).toHaveCount(0);
  await expect(details(page).getByRole('term')).toHaveText(['Format', 'Total length', 'Folder']);
  await checkA11y(page);
});

test('the menu of an album without a cover asks for no picture', async ({ page, browserName }) => {
  // The albums of the edge library have no cover: the head of the menu shows the placeholder alone.
  const id = await open(page, browserName);
  const asked: string[] = [];
  page.on('request', (request) => {
    if (request.url().includes(`/api/images/album/${id}`)) asked.push(request.url());
  });
  await hero(page).getByRole('button', { name: 'More actions for Due rive' }).click();
  await expect(page.getByRole('menu', { name: 'Actions for Due rive' })).toBeVisible();
  await expect(page.locator('.menu-head-cover .cover')).toBeVisible();
  expect(asked).toEqual([]);
});
