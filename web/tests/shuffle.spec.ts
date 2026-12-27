import type { Page } from '@playwright/test';
import { listener, mute, newUser, queued, saveQueue } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { albumId, trackId } from './library';

// "Play" and "Shuffle" wherever they are, against the test server (tests/server.sh). Each test has a
// user of its own: plays, disabled tracks and the queue are per user.
// The albums of the edge library have no cover: GET /api/images/album/{id} answers 404.
test.use({ expectedErrors: [/status of 404/] });

const origin = { 'sec-fetch-site': 'same-origin' };

type Track = { id: number; duration_ms: number; disabled: boolean };

const get = async <T>(page: Page, path: string) =>
  (await (await page.request.get(path)).json()) as T;
const idsOf = (tracks: { id: number }[]) => tracks.map((t) => t.id);
const sorted = (ids: number[]) => ids.toSorted((a, b) => a - b);

/** The tracks of the library for `query`, in order, once the scan of the test server has found them. */
async function tracks(page: Page, query = ''): Promise<Track[]> {
  await trackId(page, 'Lungo');
  return (await get<{ items: Track[] }>(page, `/api/tracks?limit=500&${query}`)).items;
}

/** The tracks of an album, by disc and number. */
async function albumTracks(page: Page, id: number): Promise<number[]> {
  const { discs } = await get<{ discs: { tracks: Track[] }[] }>(page, `/api/albums/${id}`);
  return idsOf(discs.flatMap((disc) => disc.tracks));
}

/** A playlist of the user; resolves its id. */
async function playlist(page: Page, data: object): Promise<number> {
  const made = await page.request.post('/api/playlists', { data, headers: origin });
  expect(made.status()).toBe(201);
  return ((await made.json()) as { id: number }).id;
}

const button = (page: Page, name: string) =>
  page.getByRole('main').getByRole('button', { name, exact: true });

/** The tracks of the queue that `act` starts: a pause saves it at once, before the short tracks end. */
async function started(page: Page, act: () => Promise<void>): Promise<number[]> {
  const queue = await queued(page, async () => {
    await act();
    await page.getByRole('banner').getByRole('button', { name: 'Pause', exact: true }).click();
  });
  return queue.track_ids;
}

/** The queue after a press of "Shuffle" in the player, which was `on` or off. */
async function pressShuffle(page: Page, on: boolean): Promise<number[]> {
  await page.getByRole('button', { name: /^Open the player/ }).click();
  const toggle = page
    .getByRole('region', { name: 'Player' })
    .getByRole('button', { name: 'Shuffle', exact: true });
  await expect(toggle).toHaveAttribute('aria-pressed', String(on));
  const { track_ids } = await queued(page, () => toggle.click());
  await expect(toggle).toHaveAttribute('aria-pressed', String(!on));
  return track_ids;
}

/** Each draw gives 0.5: with four tracks or more, a shuffle never leaves them in order. */
const drawHalf = (page: Page) =>
  page.addInitScript(() => {
    Math.random = () => 0.5;
  });

test('"Shuffle" on Tracks draws from the whole filtered list as it is now', async ({
  page,
  browserName
}) => {
  await newUser(page, `shuffle-tracks-${browserName}`);
  await mute(page, browserName === 'firefox');
  // The page has loaded only the start of a long list: three rows.
  await page.route(/\/api\/tracks\?(?!.*random=true)/, async (route) => {
    const response = await route.fetch();
    const json = (await response.json()) as { items: Track[]; next: string | null };
    json.items = json.items.slice(0, 3);
    json.next = null;
    await route.fulfill({ response, json });
  });
  await page.goto('/tracks');
  await page.getByRole('button', { name: 'Sort by title, A to Z' }).click();
  await page.getByRole('button', { name: /^Never played/ }).click();
  await expect(page.getByRole('table', { name: 'Tracks' }).getByRole('row')).toHaveCount(4);
  // Another device plays one of them, which sends no event, and disables another.
  const [heard, off] = await tracks(page, 'unplayed=true');
  const played = await page.request.post('/api/plays', {
    data: {
      track_id: heard.id,
      played_at: Math.floor(Date.now() / 1000) - 60,
      listened_ms: heard.duration_ms
    },
    headers: origin
  });
  expect(played.status()).toBe(204);
  const disabled = await page.request.put(`/api/disabled-tracks/${off.id}`, { headers: origin });
  expect(disabled.ok()).toBe(true);
  const left = idsOf((await tracks(page, 'unplayed=true&sort=title')).filter((t) => !t.disabled));
  expect(left.length).toBeGreaterThan(3);

  const queue = await started(page, () => button(page, 'Shuffle').click());
  expect(sorted(queue)).toEqual(sorted(left));
  await checkA11y(page);
  // Without shuffle the queue is the list, as the page sorts it.
  expect(await pressShuffle(page, true)).toEqual(left);
});

test('"Shuffle" on a long smart playlist draws from all of it', async ({ page, browserName }) => {
  await newUser(page, `shuffle-smart-${browserName}`);
  await mute(page, browserName === 'firefox');
  const all = idsOf(await tracks(page));
  const smart = { v: 1, match: 'all', rules: [], order: 'title' };
  const id = await playlist(page, { name: 'Everything', smart });
  const path = `/api/playlists/${id}?limit=500`;
  const { tracks: entries } = await get<{ tracks: { track_id: number }[] }>(page, path);
  // The page shows the first 500 tracks: here three.
  await page.route(`**/api/playlists/${id}?*`, async (route) => {
    if (route.request().url().includes('random=true')) return route.continue();
    const response = await route.fetch();
    const json = (await response.json()) as { tracks: unknown[] };
    json.tracks = json.tracks.slice(0, 3);
    await route.fulfill({ response, json });
  });
  const starts: string[] = [];
  page.on('request', (r) => {
    if (r.url().endsWith(`/api/playlists/${id}/played`)) starts.push(r.method());
  });
  await page.goto(`/playlists/${id}`);
  await expect(page.getByRole('heading', { level: 1, name: 'Everything' })).toBeVisible();

  const queue = await started(page, () => button(page, 'Shuffle').click());
  expect(sorted(queue)).toEqual(sorted(all));
  expect(starts).toEqual(['POST']);
  await checkA11y(page);
  expect(await pressShuffle(page, true)).toEqual(entries.map((entry) => entry.track_id));
});

/** The pages with both buttons, and what "Play" plays there. */
const places: Record<string, (page: Page) => Promise<{ path: string; order: number[] }>> = {
  Tracks: async (page) => ({ path: '/tracks', order: idsOf(await tracks(page)) }),
  'an album': async (page) => {
    const id = await albumId(page, 'Due rive');
    return { path: `/albums/${id}`, order: await albumTracks(page, id) };
  },
  'an artist': async (page) => {
    const album = await albumId(page, 'Ospiti');
    const { artist_id } = await get<{ artist_id: number }>(page, `/api/albums/${album}`);
    const path = `/artists/${artist_id}`;
    const { albums } = await get<{ albums: { id: number }[] }>(page, `/api${path}`);
    expect(albums.length).toBeGreaterThan(1);
    const order = await Promise.all(albums.map((a) => albumTracks(page, a.id)));
    return { path, order: order.flat() };
  },
  'a playlist': async (page) => {
    const order = (await albumTracks(page, await albumId(page, 'Due rive'))).reverse();
    const id = await playlist(page, { name: 'Backwards' });
    const added = await page.request.post(`/api/playlists/${id}/tracks`, {
      data: { tracks: order },
      headers: origin
    });
    expect(added.ok()).toBe(true);
    return { path: `/playlists/${id}`, order };
  }
};

for (const [name, open] of Object.entries(places)) {
  test(`"Play" on ${name} starts in order, also with shuffle on`, async ({ page, browserName }) => {
    await newUser(page, `play-${browserName}`);
    await mute(page, browserName === 'firefox');
    await drawHalf(page);
    const { path, order } = await open(page);
    await page.goto(path);
    // The list has loaded: the link of a track to its artist, or of the artist to an album.
    await expect(page.getByRole('main').getByRole('link').first()).toBeVisible();

    const mixed = await started(page, () => button(page, 'Shuffle').click());
    expect(mixed).not.toEqual(order);
    expect(sorted(mixed)).toEqual(sorted(order));
    expect(await started(page, () => button(page, 'Play').click())).toEqual(order);
    await checkA11y(page);
  });
}

test('a mix of the Home starts in order, also with shuffle on, and the player mixes it', async ({
  page,
  browserName
}) => {
  await newUser(page, `play-mix-${browserName}`);
  await mute(page, browserName === 'firefox');
  await drawHalf(page);
  await page.goto(`/albums/${await albumId(page, 'Due rive')}`);
  await started(page, () => button(page, 'Shuffle').click());
  // Without a reload, so shuffle stays on.
  await page.getByRole('link', { name: 'Home', exact: true }).click();
  const mix = page.waitForResponse('**/api/mixes/*');
  const queue = await started(page, () => button(page, 'Play Never played').click());
  const { tracks } = (await (await mix).json()) as { tracks: Track[] };
  expect(tracks.length).toBeGreaterThan(3);
  expect(queue).toEqual(idsOf(tracks));

  const mixed = await pressShuffle(page, false);
  expect(mixed).not.toEqual(queue);
  expect(sorted(mixed)).toEqual(sorted(queue));
  await checkA11y(page);
});

test('"Shuffle" with nothing to play says so and leaves the queue alone', async ({
  page,
  browserName
}) => {
  await saveQueue(page, await listener(page, `shuffle-none-${browserName}`, browserName));
  await page.goto('/tracks');
  await page.getByRole('button', { name: /^Disabled/ }).click();
  await expect(page.getByText('No tracks match these filters.')).toBeVisible();
  await button(page, 'Shuffle').click();
  await expect(page.getByText('No tracks to play.')).toBeVisible();
  await checkA11y(page);

  await page.getByRole('button', { name: 'Open the player: Lungo' }).click();
  const panel = page.getByRole('region', { name: 'Player' });
  await expect(panel.getByRole('button', { name: 'Shuffle', exact: true })).toHaveAttribute(
    'aria-pressed',
    'false'
  );
  await expect(panel.getByRole('listitem')).toContainText(['Blu', 'traccia_03_finale(1)']);
});

test.describe('when the server fails', () => {
  test.use({ expectedErrors: [/status of (404|500)/] });

  test('"Shuffle" on Tracks says so', async ({ page, browserName }) => {
    await newUser(page, `shuffle-failed-${browserName}`);
    await page.route(/\/api\/tracks\?.*random=true/, (route) => route.fulfill({ status: 500 }));
    await page.goto('/tracks');
    await button(page, 'Shuffle').click();
    await expect(page.getByText('Something went wrong.')).toBeVisible();
    await checkA11y(page);
  });
});
