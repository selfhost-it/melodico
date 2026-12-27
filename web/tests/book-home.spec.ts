import type { APIRequestContext, Page } from '@playwright/test';
import { progress } from './home-books';
import { mute, newUser, saveQueue, signInAs } from './accounts';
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
  const singleBookRequests: string[] = [];
  page.on('request', (req) => {
    const { pathname, searchParams } = new URL(req.url());
    if (pathname === '/api/audiobooks' && searchParams.get('limit') === '1') {
      singleBookRequests.push(req.url());
    }
  });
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
  // Play saves at once, and Home reads its books again after each save.
  const started = page.waitForResponse('**/api/audiobooks?sort=home&limit=7');
  await tile.getByRole('button', { name: 'Riprendi The Lighthouse' }).click();
  await started;
  await expect(tile).not.toContainText('Capitolo 7 di 24');
  const saved = page.waitForResponse(
    (r) => r.url().endsWith('/progress') && r.request().method() === 'PUT'
  );
  const reads: string[] = [];
  page.on('request', (req) => {
    const url = new URL(req.url());
    if (url.pathname === '/api/audiobooks') reads.push(url.search);
  });
  const refreshed = page.waitForResponse('**/api/audiobooks?sort=home&limit=7');
  await tile.getByRole('button', { name: 'Metti in pausa The Lighthouse' }).click();
  const { position_ms, chapter_idx } = await (await saved).json();
  expect(position_ms).toBeGreaterThan(6000);
  expect((await refreshed).status()).toBe(200);
  expect(reads).toEqual(['?sort=home&limit=7']);
  await expect(tile).toContainText(`Capitolo ${chapter_idx + 1} di 24`);
  await progress(page, book.title, 'end');
  await page.reload();
  await expect(page.getByRole('region', { name: 'La tua settimana' })).toBeVisible();
  await expect(music).toHaveCount(0);
  await expect(tile).toHaveCount(0);
  await expect(page.getByText(/un audiolibro a metà\./)).toHaveCount(0);
  expect(singleBookRequests).toEqual([]);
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

test('reconnection reloads another device’s progress, finish and reset in one read', async ({
  page,
  request
}) => {
  const username = await newUser(page, 'home-device');
  await signInAs({ request }, username);
  const old = await progress(page, 'The Lighthouse', 6000);
  const next = await progress(page, 'Crossing', 'end');
  // Drop only this tab's stream. The next connection follows the same backoff as a real outage.
  await page.addInitScript(() => {
    window.EventSource = class extends EventSource {
      constructor(url: string | URL, options?: EventSourceInit) {
        super(url, options);
        this.addEventListener('open', () => {
          document.documentElement.dataset.connected = 'true';
          window.addEventListener(
            'disconnect',
            () => {
              delete document.documentElement.dataset.connected;
              this.dispatchEvent(new Event('error'));
            },
            { once: true }
          );
        });
      }
    };
  });
  await page.goto('/');
  const tile = resume(page);
  await expect(tile).toContainText(old.title);
  const shelf = page.getByRole('region', { name: 'Audiolibri', exact: true });
  const links = shelf.getByRole('listitem').getByRole('link');
  const reads: string[] = [];
  page.on('request', (req) => {
    const url = new URL(req.url());
    if (url.pathname === '/api/audiobooks') reads.push(url.search);
  });
  async function reconnect() {
    await expect(page.locator('html')).toHaveAttribute('data-connected', 'true');
    reads.length = 0;
    const updated = page.waitForResponse('**/api/audiobooks?sort=home&limit=7');
    await page.evaluate(() => window.dispatchEvent(new Event('disconnect')));
    expect((await updated).status()).toBe(200);
    expect(reads).toEqual(['?sort=home&limit=7']);
  }
  const position = (id: number) => '/api/audiobooks/' + id + '/progress';
  for (const [at, title] of [
    [1000, next.title],
    [next.duration_ms, old.title]
  ] as const) {
    expect(
      (await request.put(position(next.id), { headers, data: { position_ms: at } })).ok()
    ).toBe(true);
    await reconnect();
    await expect(tile).toContainText(title);
    await expect(links.first()).toContainText(title);
    await expect(links).toHaveCount(3);
  }
  expect((await request.delete(position(old.id), { headers })).status()).toBe(204);
  await reconnect();
  await expect(tile).toHaveCount(0);
  await expect(links.last()).toContainText(next.title);
  await checkA11y(page);
});
