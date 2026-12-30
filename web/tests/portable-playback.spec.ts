import type { Page } from '@playwright/test';
import { mute, newUser } from './accounts';
import { headers, makePlaylist } from './cover-helpers';
import { checkA11y, expect, test } from './fixtures';
import { albumId, trackId } from './library';
import { holdStreams } from './row-click';

test.use({ locale: 'it-IT' });

/** Record attempts too, so a failed or duplicate report cannot go unnoticed. */
function visits(page: Page) {
  const reports: string[] = [];
  page.on('request', (request) => {
    const path = new URL(request.url()).pathname;
    if (/^\/api\/(albums|tracks)\/\d+\/(opened|started)$/.test(path)) {
      reports.push(`${request.method()} ${path}`);
    }
  });
  return reports;
}

test('searching and queuing an artist read albums without opening their pages', async ({
  page
}) => {
  await newUser(page, 'visit-artist');
  const ospiti = await albumId(page, 'Ospiti');
  const generi = await albumId(page, 'Generi');
  const reports = visits(page);
  await page.goto('/artists');
  await page.getByRole('button', { name: 'Cerca album, artisti, brani' }).click();
  await page.getByRole('combobox', { name: 'Cerca nella libreria' }).fill('Lena Varo');
  const artist = page
    .getByRole('group', { name: 'Artisti', exact: true })
    .getByRole('option', { name: /Lena Varo/ });
  await expect(artist).toBeVisible();
  await checkA11y(page);
  expect(reports).toEqual([]);

  await artist.click();
  await page.getByRole('button', { name: 'Altre azioni per Lena Varo' }).click();
  const reads = [ospiti, generi].map((id) => page.waitForResponse(`**/api/albums/${id}`));
  await page.getByRole('menuitem', { name: 'Aggiungi alla coda' }).click();
  for (const read of reads) expect((await read).status()).toBe(200);
  await expect(page.getByText('Aggiunto alla coda: Lena Varo')).toBeVisible();
  expect(reports).toEqual([]);

  const albums = page.getByRole('region', { name: 'Album nella tua libreria' });
  const link = albums.getByRole('link', { name: 'Ospiti' });
  await link.hover();
  await checkA11y(page);
  expect(reports).toEqual([]);
  const opened = page.waitForResponse(`**/api/albums/${ospiti}/opened`);
  await link.click();
  expect((await opened).status()).toBe(204);
  await expect(page.getByRole('heading', { level: 1, name: 'Ospiti' })).toBeVisible();
  await checkA11y(page);
  expect(reports).toEqual([`POST /api/albums/${ospiti}/opened`]);
});

/** The 8 s track starts inside the preload window. The next one belongs to another album. */
async function playlist(page: Page, browserName: string) {
  await newUser(page, 'visit-playlist');
  await mute(page, browserName === 'firefox');
  const first = await trackId(page, 'Prima', 'Senza pause');
  const next = await trackId(page, 'Lungo');
  const id = await makePlaylist(page);
  const added = await page.request.post(`/api/playlists/${id}/tracks`, {
    data: { tracks: [first, next] },
    headers
  });
  expect(added.ok()).toBe(true);
  const reports = visits(page);
  await page.goto(`/playlists/${id}`);
  const play = page.getByRole('main').getByRole('button', { name: 'Riproduci', exact: true });
  await expect(play).toBeVisible();
  expect(reports).toEqual([]);
  return { first, next, play, reports };
}

test('interrupting a playlist while its first stream loads reports no playback', async ({
  page,
  browserName
}) => {
  await holdStreams(page);
  const { first, play, reports } = await playlist(page, browserName);
  const stream = page.waitForRequest(`**/api/tracks/${first}/stream?**`);
  await play.click();
  expect((await stream).method()).toBe('GET');
  const top = page.getByRole('banner');
  await top.getByRole('button', { name: 'Pausa', exact: true }).click();
  await expect(top.getByRole('button', { name: 'Riproduci', exact: true })).toBeVisible();
  await checkA11y(page);
  expect(reports).toEqual([]);
});

test('playlist playback reports each track when it starts, including the preloaded one', async ({
  page,
  browserName
}) => {
  const { first, next, play, reports } = await playlist(page, browserName);
  const started = page.waitForResponse(`**/api/tracks/${first}/started`);
  const preload = page.waitForResponse(
    (response) =>
      response.request().method() === 'GET' &&
      response.url().includes(`/api/tracks/${next}/stream?`)
  );
  await play.click();
  expect((await started).status()).toBe(204);
  expect((await preload).ok()).toBe(true);
  const top = page.getByRole('banner');
  await top.getByRole('button', { name: 'Pausa', exact: true }).click();
  await expect(top.getByRole('button', { name: 'Apri il player: Prima' })).toBeVisible();
  expect(reports).toEqual([`POST /api/tracks/${first}/started`]);

  const second = page.waitForResponse(`**/api/tracks/${next}/started`);
  await page.getByRole('button', { name: 'Riproduci Lungo' }).click();
  expect((await second).status()).toBe(204);
  await expect(top.getByRole('button', { name: 'Apri il player: Lungo' })).toBeVisible();
  await top.getByRole('button', { name: 'Pausa', exact: true }).click();
  await top.getByRole('button', { name: 'Riproduci', exact: true }).click();
  await checkA11y(page);
  expect(reports).toEqual([
    `POST /api/tracks/${first}/started`,
    `POST /api/tracks/${next}/started`
  ]);
});
