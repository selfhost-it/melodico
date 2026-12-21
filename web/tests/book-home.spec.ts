import type { APIRequestContext, Page } from '@playwright/test';
import { progress } from './home-books';
import { mute, newUser, saveQueue } from './accounts';
import { checkA11y, expect, signIn, test } from './fixtures';
import { albumId } from './library';

test.use({ locale: 'it-IT' });

const headers = { 'sec-fetch-site': 'same-origin' };
const resume = (page: Page) =>
  page.getByRole('region', { name: 'Riprendi audiolibro', exact: true });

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

test('Home hides album resume and shows chapter statistics until the book ends', async ({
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
  await expect(music).toHaveCount(0);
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
  await expect(tile).toHaveCSS('background-image', /linear-gradient/);
  await expect(tile).toContainText('Capitolo 7 di 24 · mancano');
  await expect(tile).toContainText('25%');
  await expect(music).toHaveCount(0);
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
  await expect(page.getByRole('region', { name: 'La tua settimana' })).toBeVisible();
  await expect(music).toHaveCount(0);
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
  await expect(page.getByRole('region', { name: 'Audiolibri', exact: true })).toBeVisible();
  await expect(resume(page)).toHaveCount(0);
  await checkA11y(page);
  await progress(page, 'The Open Road', 500);
  await page.reload();
  const tile = resume(page);
  await expect(tile).toContainText('The Open Road');
  await expect(tile).not.toContainText('letto da');
  await expect(page.getByText('Hai un audiolibro a metà.')).toBeVisible();
  await page.setViewportSize({ width: 390, height: 844 });
  await checkA11y(page);
  await tile.getByRole('button', { name: 'Riprendi The Open Road' }).click();
  const opener = page
    .getByRole('banner')
    .getByRole('button', { name: /Apri il player: .+, The Open Road/ });
  await opener.click();
  const panel = page.getByRole('region', { name: 'Player', exact: true });
  await expect(panel).toBeInViewport({ ratio: 1 });
  await checkA11y(page);
  await panel.getByRole('button', { name: 'Chiudi audiolibro' }).click();
  await expect(page.locator('header .pill')).toHaveCount(0);
  await expect(page.locator('#main')).toBeFocused();
  expect(unexpected).toEqual([]);
});

test('Home never queries a disabled audiobook library', async ({ page, request }) => {
  await libraries(page, request, false);
  const books: string[] = [];
  page.on('request', (req) => {
    if (req.url().includes('/api/audiobooks')) books.push(req.url());
  });
  await page.goto('/');
  await expect(page.getByRole('region', { name: 'La tua settimana' })).toBeVisible();
  await expect(resume(page)).toHaveCount(0);
  await checkA11y(page);
  await expect(page.getByRole('region', { name: 'Audiolibri', exact: true })).toHaveCount(0);
  expect(books).toEqual([]);
});
