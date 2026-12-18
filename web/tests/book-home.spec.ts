import type { APIRequestContext, Page } from '@playwright/test';
import type { Audiobook } from '../src/lib/audiobooks/types';
import { mute, newUser, saveQueue } from './accounts';
import { checkA11y, expect, signIn, test } from './fixtures';
import { albumId } from './library';

test.use({ locale: 'it-IT' });

const headers = { 'sec-fetch-site': 'same-origin' };
const resume = (page: Page) =>
  page.getByRole('region', { name: 'Riprendi audiolibro', exact: true });

async function progress(page: Page, title: string, position: number | 'end') {
  const { items } = (await (await page.request.get('/api/audiobooks')).json()) as {
    items: Audiobook[];
  };
  const book = items.find((b) => b.title === title)!;
  const response = await page.request.put('/api/audiobooks/' + book.id + '/progress', {
    headers,
    data: { position_ms: position === 'end' ? book.duration_ms : position }
  });
  expect(response.ok()).toBe(true);
  return book;
}

async function libraries(page: Page, request: APIRequestContext, books: boolean) {
  const username = await newUser(page, 'home-libraries');
  await signIn({ request });
  const list = await request.get('/api/admin/users');
  const { users } = (await list.json()) as { users: { id: number; username: string }[] };
  const id = users.find((user) => user.username === username)!.id;
  const response = await request.patch('/api/admin/users/' + id, {
    headers,
    data: { libraries: { music: !books, audiobooks: books, radio: false } }
  });
  expect(response.status()).toBe(204);
  await request.post('/api/auth/logout', { headers });
}

test('Home keeps album resume and shows chapter statistics until the book ends', async ({
  page,
  browserName
}) => {
  await newUser(page, 'home-books');
  await mute(page, browserName === 'firefox');
  const id = await albumId(page, 'Ospiti');
  const { discs } = (await (await page.request.get('/api/albums/' + id)).json()) as {
    discs: { tracks: { id: number }[] }[];
  };
  await saveQueue(
    page,
    discs.flatMap((d) => d.tracks.map((t) => t.id))
  );
  await page.goto('/');
  const music = page.getByRole('region', { name: 'Riprendi', exact: true });
  await expect(music.getByRole('link', { name: 'Ospiti' })).toBeVisible();
  await expect(resume(page)).toHaveCount(0);
  await checkA11y(page);

  const book = await progress(page, 'The Lighthouse', 6000);
  await page.reload();
  const tile = resume(page);
  await expect(page.getByText(/un audiolibro a metà\./)).toBeVisible();
  await expect(tile.getByRole('link', { name: book.title })).toHaveAttribute(
    'href',
    '/audiobooks/' + book.id
  );
  await expect(tile).toContainText('letto da Mia Vale');
  await expect(tile).toContainText('Capitolo 7 di 24 · mancano');
  await expect(tile).toContainText('25%');
  await expect(music.getByRole('link', { name: 'Ospiti' })).toBeVisible();
  await checkA11y(page);
  await tile.getByRole('button', { name: 'Riprendi The Lighthouse' }).click();
  await expect(tile).not.toContainText('Capitolo 7 di 24');
  const saved = page.waitForResponse(
    (r) => r.url().endsWith('/progress') && r.request().method() === 'PUT'
  );
  await tile.getByRole('button', { name: 'Metti in pausa The Lighthouse' }).click();
  expect((await (await saved).json()).position_ms).toBeGreaterThan(6000);
  await progress(page, book.title, 'end');
  await page.reload();
  await expect(music).toBeVisible();
  await expect(tile).toHaveCount(0);
  await expect(page.getByText(/un audiolibro a metà\./)).toHaveCount(0);
});

test('Audiobooks alone has no music requests or missing narrator label', async ({
  page,
  request,
  browserName
}) => {
  await libraries(page, request, true);
  await mute(page, browserName === 'firefox');
  const unexpected: string[] = [];
  page.on('request', (req) => {
    if (/\/api\/me\/(queue|mixes)/.test(req.url())) unexpected.push(req.url());
  });
  await page.goto('/');
  await expect(page.getByRole('link', { name: 'Esplora gli audiolibri' })).toBeVisible();
  await expect(resume(page)).toHaveCount(0);
  await checkA11y(page);
  await progress(page, 'The Open Road', 500);
  await page.reload();
  const tile = resume(page);
  await expect(tile).toContainText('Ada North');
  await expect(tile).not.toContainText('letto da');
  await expect(page.getByText('Hai un audiolibro a metà.')).toBeVisible();
  await page.setViewportSize({ width: 390, height: 844 });
  await checkA11y(page);
  await tile.getByRole('button', { name: 'Riprendi The Open Road' }).click();
  await expect(
    page.getByRole('banner').getByRole('button', { name: /Apri il player: Cap\./ })
  ).toBeVisible();
  expect(unexpected).toEqual([]);
});

test('Home never queries a disabled audiobook library', async ({ page, request }) => {
  await libraries(page, request, false);
  const books: string[] = [];
  page.on('request', (req) => {
    if (req.url().includes('/api/audiobooks')) books.push(req.url());
  });
  await page.goto('/');
  await expect(page.getByRole('region', { name: 'Riprendi', exact: true })).toBeVisible();
  await expect(resume(page)).toHaveCount(0);
  await checkA11y(page);
  expect(books).toEqual([]);
});
