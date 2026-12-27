import type { Page } from '@playwright/test';
import type { AudiobookDetail } from '../src/lib/audiobooks/types';
import { mute, newUser } from './accounts';
import { library, setProgress, watchBookAudio } from './audiobook-fixtures';
import { checkA11y, expect, test } from './fixtures';
import { countingProxy } from './proxy';

test.use({
  locale: 'it-IT',
  expectedErrors: [
    /^Failed to load resource: |establish a connection to the server at \S+\/api\/events/
  ]
});

async function book(page: Page, browser: string) {
  await newUser(page, 'book-network');
  await mute(page, browser === 'firefox');
  const id = (await library(page)).find((b) => b.title === 'The Open Road')!.id;
  const path = '/audiobooks/' + id;
  const detail = async () =>
    (await (await page.request.get('/api' + path)).json()) as AudiobookDetail;
  // The last file is a five-minute MP3 served with Content-Length.
  const chapter = (await detail()).chapters.at(-1)!;
  await setProgress(page, id, chapter.start_ms);
  const position = async () => (await detail()).book.progress!.position_ms - chapter.start_ms;
  const { read: audio, arm } = await watchBookAudio(page);
  const play = async (server = '') => {
    await page.goto(server + path);
    await page
      .getByRole('button', { name: /^Riprendi/ })
      .first()
      .click();
  };
  return { audio, play, position, arm };
}

test('a cut book stream resumes in the same file when the network returns', async ({
  page,
  browserName,
  baseURL
}) => {
  const { audio, play, position, arm } = await book(page, browserName);
  const proxy = await countingProxy(baseURL!, 60_000);
  try {
    await play(proxy.url);
    await expect.poll(async () => (await audio()).heard).toBeGreaterThan(1.2);
    expect(proxy.log.find((hit) => hit.stream)?.stream).toBe('original');
    proxy.network(false);
    await page.context().setOffline(true);
    // WebKit can leave the element silent without firing error. The player releases it.
    const resumed = await arm(false);
    const pause = page.getByRole('banner').getByRole('button', { name: 'Pausa', exact: true });
    await expect(pause).toBeVisible();
    proxy.network(true);
    await page.context().setOffline(false);
    const at = await resumed();
    await expect.poll(async () => (await audio()).time).toBeGreaterThan(at + 1);
    await pause.click();
    await expect.poll(position).toBeGreaterThan((at + 0.5) * 1000);
    expect(await position()).toBeLessThan(30_000);
    await checkA11y(page);
  } finally {
    await page.close();
    await proxy.close();
  }
});

test('a busy book waits for a slot and a missing book still reports the error', async ({
  page,
  browserName
}) => {
  const { audio, play, position } = await book(page, browserName);
  const requests: number[] = [];
  let missing = false;
  await page.route('**/api/audiobooks/*/files/*/stream?*', async (route) => {
    if (missing) return route.fulfill({ status: 404, json: { error: { code: 'not_found' } } });
    if (route.request().resourceType() === 'fetch') requests.push(Date.now());
    if (requests.length >= 2) return route.continue();
    await route.fulfill({
      status: 503,
      headers: { 'Retry-After': '2' },
      json: { error: { code: 'transcode_busy' } }
    });
  });
  await play();
  await expect.poll(async () => (await audio()).time).toBeGreaterThan(1);
  expect(requests[1] - requests[0]).toBeGreaterThanOrEqual(1900);
  const top = page.getByRole('banner');
  await top.getByRole('button', { name: 'Pausa', exact: true }).click();
  await expect.poll(position).toBeGreaterThan(0);
  const saved = await position();
  missing = true;
  await top.getByRole('button', { name: 'Riproduci', exact: true }).click();
  await expect(page.getByText('Impossibile riprodurre l’audiolibro.')).toBeVisible();
  expect(await position()).toBe(saved);
  await checkA11y(page);
});
