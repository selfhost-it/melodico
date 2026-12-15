import type { Locator, Page } from '@playwright/test';
import { mute, newUser } from './accounts';
import { devURL } from './dev';
import { checkA11y, expect, test } from './fixtures';
import { trackId } from './library';

// The shared actions on tracks, albums and artists, on their development page against the
// test server (tests/server.sh). Each test has a user of its own: ratings, favorites and disabled
// tracks are per user. The track "Blu" is on the album "Blu" of the artist "Pittori" (synthlib, edge).
test.use({ baseURL: devURL });

type Opened = { id: number; album: number; artist: number };

/** The page of the actions on "Blu", signed in as a new user with `role`. */
async function open(
  page: Page,
  browserName: string,
  role: 'user' | 'listener' = 'user'
): Promise<Opened> {
  await newUser(page, `actions-${role}-${browserName}`, role);
  await mute(page, browserName === 'firefox');
  const id = await trackId(page, 'Blu');
  const answer = await page.request.get('/api/tracks?limit=500');
  const { items } = (await answer.json()) as {
    items: { id: number; album_id: number; artists: { id: number }[] }[];
  };
  const track = items.find((t) => t.id === id)!;
  // The rights of the user decide the entries: wait for them, so a missing entry is not a slow one.
  const me = page.waitForResponse((r) => r.url().endsWith('/api/auth/me'));
  await page.goto(`/dev/actions?track=${id}`);
  await me;
  for (const name of ['track', 'album', 'artist']) {
    await expect(page.getByRole('region', { name })).toBeVisible();
  }
  return { id, album: track.album_id, artist: track.artists[0].id };
}

const region = (page: Page, name: string) => page.getByRole('region', { name });

/** The entries of `menu`, as they read. */
const entries = (menu: Locator) =>
  expect.poll(async () =>
    (await menu.getByRole('menuitem').allTextContents()).map((t) => t.trim())
  );

/** Opens the context menu of a region with a right click on its name. */
async function rightClick(page: Page, name: string, title: string) {
  await region(page, name).getByText(title, { exact: true }).click({ button: 'right' });
  const menu = page.getByRole('menu');
  await expect(menu).toBeVisible();
  return menu;
}

test('the menu of a track queues, downloads and disables it', async ({ page, browserName }) => {
  const { id } = await open(page, browserName);
  const menu = await rightClick(page, 'track', 'Blu');
  // The Tracks page: the menu is named after the track, which heads it with its artist and length.
  await expect(page.getByRole('menu', { name: 'Actions for Blu' })).toBeVisible();
  await expect(menu.getByText(/^Pittori · \d+:\d\d$/)).toBeVisible();
  await entries(menu).toEqual([
    'Play next',
    'Add to queue',
    'Add to playlistChoose a playlist',
    'Go to album',
    'Go to artist',
    'Download',
    'Disable trackStays greyed out and is not played'
  ]);
  await checkA11y(page);
  await menu.getByRole('menuitem', { name: 'Play next' }).click();
  await expect(page.getByText('Playing next: Blu')).toBeVisible();
  await expect(page.getByTestId('queue')).toHaveText(String(id));

  // From the keyboard: Shift+F10 on anything inside the row.
  await region(page, 'track').getByRole('button', { name: 'Play Blu' }).focus();
  await page.keyboard.press('Shift+F10');
  await page.getByRole('menuitem', { name: 'Add to queue' }).click();
  await expect(page.getByText('Added to the queue: Blu')).toBeVisible();
  await expect(page.getByTestId('queue')).toHaveText(`${id},${id}`);

  // The same entries behind "More actions".
  const download = page.waitForEvent('download');
  await region(page, 'track').getByRole('button', { name: 'More actions for Blu' }).click();
  await page.getByRole('menuitem', { name: 'Download' }).click();
  expect((await download).suggestedFilename()).toMatch(/\.mp3$/);

  await (
    await rightClick(page, 'track', 'Blu')
  )
    .getByRole('menuitem', { name: /^Disable/ })
    .click();
  await expect(page.getByText('Disabled: Blu. It won’t be played.')).toBeVisible();
  const disabled = await page.request.get('/api/tracks?disabled=true');
  expect(((await disabled.json()) as { items: { id: number }[] }).items.map((t) => t.id)).toContain(
    id
  );
  const again = await rightClick(page, 'track', 'Blu');
  await expect(again.getByRole('menuitem', { name: 'Play next' })).toHaveAttribute(
    'aria-disabled',
    'true'
  );
  await again.getByRole('menuitem', { name: /^Enable track/ }).click();
  await expect(page.getByText('Enabled again: Blu')).toBeVisible();
});

test('the menu goes to the album and to the artist', async ({ page, browserName }) => {
  const { id, album, artist } = await open(page, browserName);
  await (
    await rightClick(page, 'track', 'Blu')
  )
    .getByRole('menuitem', { name: 'Go to album' })
    .click();
  await expect(page).toHaveURL(`/albums/${album}`);
  await page.goto(`/dev/actions?track=${id}`);
  await (
    await rightClick(page, 'track', 'Blu')
  )
    .getByRole('menuitem', { name: 'Go to artist' })
    .click();
  await expect(page).toHaveURL(`/artists/${artist}`);
});

test('albums and artists play and queue their tracks', async ({ page, browserName }) => {
  const { id } = await open(page, browserName);
  await region(page, 'track').getByRole('button', { name: 'Play Blu' }).click();
  await expect(page.getByTestId('queue')).toHaveText(String(id));
  const album = await rightClick(page, 'album', 'Blu');
  await entries(album).toEqual([
    'Play next',
    'Add to queue',
    'Add to playlistChoose a playlist',
    'Go to artist',
    'Download'
  ]);
  await album.getByRole('menuitem', { name: 'Play next' }).click();
  await expect(page.getByText('Playing next: Blu')).toBeVisible();
  const artist = await rightClick(page, 'artist', 'Pittori');
  await expect(page.getByRole('menu', { name: 'Actions for Pittori' })).toBeVisible();
  await entries(artist).toEqual(['Play next', 'Add to queue']);
  await artist.getByRole('menuitem', { name: 'Add to queue' }).click();
  await expect(page.getByText('Added to the queue: Pittori')).toBeVisible();
  // "Blu" now, "Blu" next, the tracks of "Pittori" at the end.
  await expect(page.getByTestId('queue')).toHaveText(new RegExp(`^${id},${id}(,\\d+)+$`));
});

test('ratings and favorites are saved at once', async ({ page, browserName }) => {
  await open(page, browserName);
  const track = region(page, 'track');
  await track
    .getByRole('group', { name: 'Rating of Blu' })
    .getByRole('button', { name: '4 stars' })
    .click();
  await track.getByRole('button', { name: 'Add Blu to favorites' }).click();
  await expect(track.getByRole('button', { name: 'Remove Blu from favorites' })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  const album = region(page, 'album');
  const saved = page.waitForResponse((r) => r.url().includes('/api/ratings/album/'));
  await album.getByRole('button', { name: '1 star', exact: true }).click();
  expect((await saved).status()).toBe(204);
  await region(page, 'artist').getByRole('button', { name: 'Add Pittori to favorites' }).click();
  await checkA11y(page);

  await page.reload();
  await expect(track.getByRole('button', { name: '4 stars' })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  await expect(track.getByRole('button', { name: 'Remove Blu from favorites' })).toBeVisible();
  await expect(album.getByRole('button', { name: '1 star', exact: true })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  await expect(
    region(page, 'artist').getByRole('button', { name: 'Remove Pittori from favorites' })
  ).toBeVisible();
});

test.describe('a change the server refuses', () => {
  test.use({ expectedErrors: [/500/] });

  test('goes back, with a toast', async ({ page, browserName }) => {
    await open(page, browserName);
    await page.route('**/api/favorites/**', (route) =>
      route.fulfill({ status: 500, json: { error: { code: 'internal', message: 'Internal' } } })
    );
    const album = region(page, 'album');
    await album.getByRole('button', { name: 'Add Blu to favorites' }).click();
    await expect(page.getByText('The change was not saved. Try again.')).toBeVisible();
    await expect(album.getByRole('button', { name: 'Add Blu to favorites' })).toHaveAttribute(
      'aria-pressed',
      'false'
    );
  });
});

test('a listener sees no ratings, favorites, "Disable" or download', async ({
  page,
  browserName
}) => {
  await open(page, browserName, 'listener');
  const menu = await rightClick(page, 'track', 'Blu');
  await entries(menu).toEqual(['Play next', 'Add to queue', 'Go to album', 'Go to artist']);
  await page.keyboard.press('Escape');
  await expect(page.getByRole('group', { name: /^Rating of/ })).toHaveCount(0);
  await expect(page.getByRole('button', { name: /favorites/ })).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Play Blu' })).toHaveCount(2);
  await checkA11y(page);
});
