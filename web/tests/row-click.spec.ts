import type { Page } from '@playwright/test';
import { newUser } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { trackId } from './library';
import { holdStreams, startAndPause } from './row-click';

// A click anywhere on a row plays the list from there in the playlists, manual and smart, in the preview of
// the smart editor and on the page of an artist, as on the album page (album-row-click.spec.ts). In
// Italian. The Play button of a row does the same from the keyboard; each test ends with a tap on a phone.
test.use({ locale: 'it-IT', hasTouch: true });

const headers = { 'sec-fetch-site': 'same-origin' };
const desktop = { width: 1440, height: 900 };
const phone = { width: 390, height: 844 };

/** Makes a playlist of the signed-in user from `data`; resolves its id. */
async function create(page: Page, data: object): Promise<number> {
  const made = await page.request.post('/api/playlists', { data, headers });
  expect(made.status()).toBe(201);
  return ((await made.json()) as { id: number }).id;
}

const ids = (page: Page, titles: string[]) =>
  Promise.all(titles.map((title) => trackId(page, title)));
const rows = (page: Page) =>
  page.getByRole('table', { name: 'Brani della playlist' }).locator('.row:not(.header)');

test('a manual playlist plays from a row, unless its track is missing or disabled', async ({
  page
}) => {
  await newUser(page, 'row-manual');
  await holdStreams(page);
  const [sponda, guado, riva, foce] = await ids(page, ['Sponda', 'Guado', 'Riva', 'Foce']);
  const id = await create(page, { name: 'Da cliccare' });
  const path = `/api/playlists/${id}`;
  const tracks = [sponda, guado, riva, foce];
  const added = await page.request.post(`${path}/tracks`, { data: { tracks }, headers });
  expect(added.ok()).toBe(true);
  const off = await page.request.put(`/api/disabled-tracks/${foce}`, { headers });
  expect(off.ok()).toBe(true);
  await page.route(`**${path}?**`, async (route) => {
    const response = await route.fetch();
    const json = await response.json();
    for (const entry of json.tracks) if (entry.track_id === guado) entry.track = null;
    await route.fulfill({ response, json });
  });
  const starts: string[] = [];
  page.on('request', (request) => {
    if (request.url().endsWith(`${path}/played`)) starts.push(request.method());
  });
  await page.goto(`/playlists/${id}`);
  await expect(rows(page)).toHaveCount(4);
  const play = (i: number) => rows(page).nth(i).locator('.play');

  for (const [i, name] of [
    [1, 'Brano non disponibile'],
    [3, 'Foce']
  ] as const) {
    const row = rows(page).nth(i);
    await expect(row).not.toHaveCSS('cursor', 'pointer');
    await row.getByText(name, { exact: true }).click();
  }
  await expect(play(3)).toHaveAccessibleName('Foce: brano disattivato');
  await expect(rows(page).and(page.locator('.current'))).toHaveCount(0);

  await expect(rows(page).nth(2)).toHaveCSS('cursor', 'pointer');
  const queue = await startAndPause(page, rows(page).nth(2).locator('.name'), play(2));
  expect(queue).toMatchObject({ track_ids: [sponda, riva, foce], current_index: 1 });
  // The playlist counts as played once, when it starts.
  expect(starts).toEqual(['POST']);
  await play(0).press('Enter');
  await expect(play(0)).toHaveAccessibleName('Metti in pausa Sponda');
  await checkA11y(page);

  await page.setViewportSize(phone);
  await rows(page).nth(2).locator('.name').tap();
  await expect(play(2)).toHaveAccessibleName('Metti in pausa Riva');
  await checkA11y(page);
});

test('a smart playlist and the preview of its rules play from a row, not from its stars', async ({
  page
}) => {
  await newUser(page, 'row-smart');
  await holdStreams(page);
  const tracks = await ids(page, ['Sponda', 'Guado', 'Riva']);
  for (const [i, track] of tracks.entries()) {
    const url = `/api/ratings/track/${track}`;
    const rated = await page.request.put(url, { data: { rating: 5 - i }, headers });
    expect(rated.status()).toBe(204);
  }
  const rules = [{ field: 'rating', op: 'gte', value: 3 }];
  const smart = { v: 1, match: 'all', rules, order: 'rating', limit: null };
  const id = await create(page, { name: 'Da cliccare', smart });

  /** The rows are those of `list`: the one at `i` starts it by click and by tap, the next one by key. */
  async function check(list: number[], i: number) {
    await page.setViewportSize(desktop);
    await expect(rows(page)).toHaveCount(list.length);
    const row = rows(page).nth(i);
    await row.locator('.stars').click();
    await expect(row.locator('.play')).toHaveAccessibleName(/^Riproduci /);
    const queue = await startAndPause(page, row.locator('.name'), row.locator('.play'));
    expect(queue).toMatchObject({ track_ids: list, current_index: i });
    const next = rows(page)
      .nth(i + 1)
      .locator('.play');
    await next.press('Enter');
    await expect(next).toHaveAccessibleName(/^Metti in pausa /);
    await checkA11y(page);
    await page.setViewportSize(phone);
    await row.locator('.name').tap();
    await expect(row.locator('.play')).toHaveAccessibleName(/^Metti in pausa /);
    await checkA11y(page);
  }

  await page.goto(`/playlists/${id}`);
  await check(tracks, 1);
  await page.getByRole('link', { name: 'Modifica regole' }).click();
  await page
    .getByRole('region', { name: 'Regole' })
    .getByRole('button', { name: '4 stelle' })
    .click();
  await check(tracks.slice(0, 2), 0);

  // With the list of a select open, a tap or a click on a row of the preview only closes it.
  const list = page.getByRole('listbox');
  for (const press of ['tap', 'click'] as const) {
    await page.getByRole('combobox', { name: /^Ordina per/ })[press]();
    await expect(list).toBeVisible();
    await rows(page).nth(1).locator('.end').last()[press]();
    await expect(list).toBeHidden();
    await expect(rows(page).first().locator('.play')).toHaveAccessibleName(/^Metti in pausa /);
  }
});

type Item = { id: number; duration_ms: number; artists: { id: number; name: string }[] };

/** The artist "Lena Varo", with three tracks among "Brani più ascoltati": its id and the lists of its page. */
async function lenaVaro(page: Page) {
  await trackId(page, 'Uno', 'Ospiti');
  const library = (await (await page.request.get('/api/tracks?limit=500')).json()) as {
    items: Item[];
  };
  const hers = library.items.filter((t) => t.artists.some((a) => a.name === 'Lena Varo'));
  for (const { id, duration_ms } of hers.slice(0, 3)) {
    const played_at = Math.floor(Date.now() / 1000) - 60;
    const data = { track_id: id, played_at, listened_ms: duration_ms };
    const played = await page.request.post('/api/plays', { data, headers });
    expect(played.status()).toBe(204);
  }
  const id = hers[0].artists.find((a) => a.name === 'Lena Varo')!.id;
  const artist = (await (await page.request.get(`/api/artists/${id}`)).json()) as {
    top_tracks: Item[];
    collaborations: Item[];
  };
  expect(artist.top_tracks).toHaveLength(3);
  expect(artist.collaborations.length).toBeGreaterThan(1);
  return {
    id,
    lists: [
      ['Brani più ascoltati', artist.top_tracks.map((t) => t.id)],
      ['Collaborazioni', artist.collaborations.map((t) => t.id)]
    ] as const
  };
}

test('the page of an artist plays the whole list from a row', async ({ page }) => {
  await newUser(page, 'row-artist');
  await holdStreams(page);
  const { id, lists } = await lenaVaro(page);
  await page.goto(`/artists/${id}`);
  for (const [name, list] of lists) {
    const region = page.getByRole('region', { name }).locator('.row');
    await expect(region).toHaveCount(list.length);
    const row = region.nth(1);
    await expect(row).toHaveCSS('cursor', 'pointer');
    const queue = await startAndPause(page, row.locator('.title'), row.locator('.play'));
    expect(queue).toMatchObject({ track_ids: list, current_index: 1 });
    // With the menu of a right click open, a click on a row only closes it.
    const menu = page.getByRole('menu');
    await row.locator('.title').click({ button: 'right' });
    await expect(menu).toBeVisible();
    const { x, y } = (await region.first().locator('.title').boundingBox())!;
    await page.mouse.click(x + 4, y + 4);
    await expect(menu).toBeHidden();
    const first = region.first().locator('.play');
    await expect(first).toHaveAccessibleName(/^Riproduci /);
    await first.press('Enter');
    await expect(first).toHaveAccessibleName(/^Metti in pausa /);
  }
  await checkA11y(page);

  await page.setViewportSize(phone);
  for (const [name] of lists) {
    const row = page.getByRole('region', { name }).locator('.row').nth(1);
    await row.locator('.title').tap();
    await expect(row.locator('.play')).toHaveAccessibleName(/^Metti in pausa /);
  }
  await checkA11y(page);
});

test('a track enabled again on the page of an artist plays before the server answers', async ({
  page
}) => {
  await newUser(page, 'row-enabled');
  await holdStreams(page);
  const { id, lists } = await lenaVaro(page);
  for (const [, list] of lists) {
    const off = await page.request.put(`/api/disabled-tracks/${list[1]}`, { headers });
    expect(off.ok()).toBe(true);
  }
  await page.route('**/api/disabled-tracks/*', () => {});
  await page.goto(`/artists/${id}`);
  for (const [name] of lists) {
    const row = page.getByRole('region', { name }).locator('.row').nth(1);
    await expect(row.locator('.play')).toHaveAccessibleName(/: brano disattivato$/);
    await row.locator('.title').click({ button: 'right' });
    await page.getByRole('menuitem', { name: 'Riattiva' }).click();
    await row.locator('.title').click();
    await expect(row.locator('.play')).toHaveAccessibleName(/^Metti in pausa /);
  }
  await checkA11y(page);
});
