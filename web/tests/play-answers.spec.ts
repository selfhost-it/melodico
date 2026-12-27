import type { Page } from '@playwright/test';
import { listener, queued, saveQueue } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { albumId } from './library';

// Every "Play" that asks the server for its tracks, when the server fails or is slow. Each test has a user
// of its own, with Lungo (60 s) playing.
// The albums of the edge library have no cover: GET /api/images/album/{id} answers 404.
test.use({ expectedErrors: [/status of (404|500)/] });

const origin = { 'sec-fetch-site': 'same-origin' };
const main = (page: Page) => page.getByRole('main');
const button = (page: Page, name: string | RegExp) =>
  main(page).getByRole('button', { name, exact: true }).first();
const playing = (page: Page, title: string) =>
  page.getByRole('banner').getByRole('button', { name: new RegExp('^Open the player: ' + title) });

/** Signs in a new admin with the playlist "Evening", opens `path` and plays Lungo. Answers the playlist. */
async function open(page: Page, browserName: string, path: string): Promise<number[]> {
  // An admin: the folders are in the settings of the library.
  const ids = await listener(page, `answers-${browserName}`, browserName, 'admin');
  const made = await page.request.post('/api/playlists', {
    data: { name: 'Evening' },
    headers: origin
  });
  const { id } = (await made.json()) as { id: number };
  const evening = ids.slice(1);
  const added = await page.request.post(`/api/playlists/${id}/tracks`, {
    data: { tracks: evening },
    headers: origin
  });
  expect(added.ok()).toBe(true);
  await saveQueue(page, ids);
  await page.goto(path);
  await page.getByRole('banner').getByRole('button', { name: 'Play', exact: true }).click();
  await expect(playing(page, 'Lungo')).toBeVisible();
  return evening;
}

/** The path of an artist with albums. */
async function artist(page: Page) {
  const album = await page.request.get(`/api/albums/${await albumId(page, 'Ospiti')}`);
  return `/artists/${((await album.json()) as { artist_id: number }).artist_id}`;
}

/** Picks `label` in the menu of an album. */
const choose = (label: string) => async (page: Page) => {
  await button(page, /^Play /).click({ button: 'right' });
  await page.getByRole('menuitem', { name: label }).click();
};
const press = (name: string | RegExp) => (page: Page) => button(page, name).click();

const folder = '/settings/library/music/Pittori/2020 – Blu';

const places: [
  name: string,
  path: string | typeof artist,
  act: (page: Page) => Promise<void>,
  says?: string
][] = [
  ['an album', '/albums', press(/^Play /)],
  ['an artist', artist, press('Play')],
  ['the radio of an artist', artist, press('Artist radio')],
  ['a playlist', '/playlists', press('Play Evening')],
  ['a playlist of the Home', '/', press('Play Evening')],
  ['a mix of the Home', '/', press('Play Never played')],
  ['a folder', folder, press('Play 2020 – Blu'), 'Could not read the tracks of 2020 – Blu.'],
  [
    'a result of the search',
    '/albums',
    async (page) => {
      await page.keyboard.press('ControlOrMeta+k');
      await page.getByRole('combobox', { name: 'Search the library' }).fill('neon');
      await expect(page.getByRole('option', { name: /Neon Tide/ }).first()).toBeVisible();
      await page.keyboard.press('Shift+Enter');
    }
  ],
  ['"Play next"', '/albums', choose('Play next')],
  ['"Add to queue"', '/albums', choose('Add to queue')]
];

for (const [name, path, act, says = 'Something went wrong.'] of places) {
  test(`${name} says that the server failed, and the music goes on`, async ({
    page,
    browserName
  }) => {
    await open(page, browserName, typeof path === 'string' ? path : '/');
    if (typeof path !== 'string') {
      await page.goto(await path(page));
      await page.getByRole('banner').getByRole('button', { name: 'Play', exact: true }).click();
    }
    await expect(button(page, /^Play\b/)).toBeVisible();
    await page.route(
      /\/api\/((albums|artists|playlists|mixes)\/\w+(\?|$)|tracks\?folder=)/,
      (route) => route.fulfill({ status: 500 })
    );
    await act(page);
    await expect(page.getByText(says)).toBeVisible();
    await expect(playing(page, 'Lungo')).toBeVisible();
    await expect(
      page.getByRole('banner').getByRole('button', { name: 'Pause', exact: true })
    ).toBeVisible();
    await checkA11y(page);
  });
}

test('of two "Play" in a row the second wins, even if the first answer is the last', async ({
  page,
  browserName
}) => {
  const evening = await open(page, browserName, '/');
  const gate = Promise.withResolvers<void>();
  const first = /\/api\/playlists\/\d+\?/;
  await page.route(first, async (route) => {
    await gate.promise;
    await route.continue();
  });
  const late = page.waitForResponse(first);
  await button(page, 'Play Evening').click();
  const mix = await queued(page, () => button(page, 'Play Never played').click());
  expect(mix.track_ids).not.toEqual(evening);

  const saves: number[][] = [];
  page.on('request', (r) => {
    if (r.url().endsWith('/api/me/queue') && r.method() === 'PUT')
      saves.push((r.postDataJSON() as { track_ids: number[] }).track_ids);
  });
  gate.resolve();
  await late;
  // Longer than the wait before a save.
  await page.waitForTimeout(3000);
  expect(saves).not.toContainEqual(evening);
  await checkA11y(page);
});

test('the tracks of a folder that come after a pause do not play', async ({
  page,
  browserName
}) => {
  await open(page, browserName, folder);
  const gate = Promise.withResolvers<void>();
  const tracks = /\/api\/tracks\?folder=/;
  await page.route(tracks, async (route) => {
    await gate.promise;
    await route.continue();
  });
  const late = page.waitForResponse(tracks);
  await press('Play 2020 – Blu')(page);
  const player = page.getByRole('banner');
  await player.getByRole('button', { name: 'Pause', exact: true }).click();
  gate.resolve();
  await late;
  // Longer than the page takes to read the answer.
  await page.waitForTimeout(1000);
  await expect(playing(page, 'Lungo')).toBeVisible();
  await expect(player.getByRole('button', { name: 'Play', exact: true })).toBeVisible();
  await checkA11y(page);
});
