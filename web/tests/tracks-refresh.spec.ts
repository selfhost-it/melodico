import type { Page } from '@playwright/test';
import { newUser } from './accounts';
import { checkA11y, expect, signIn, test } from './fixtures';
import { emit, trackEvents } from './track-events';
import { PAGE, track } from './track-pages';

const list = (url: URL) =>
  url.pathname === '/api/tracks' && url.searchParams.get('limit') === String(PAGE);

/** Hold the second page. A scan changes its cursor and supersedes the pending request. */
async function pendingPage(page: Page) {
  await newUser(page, 'tracks-loading');
  await trackEvents(page);
  await page.route('**/api/images/**', (route) => route.fulfill({ status: 204 }));
  const release = Promise.withResolvers<void>();
  const pending = Promise.withResolvers<void>();
  const cursors: (string | null)[] = [];
  await page.route(list, async (route) => {
    const cursor = new URL(route.request().url()).searchParams.get('cursor');
    cursors.push(cursor);
    if (cursor === 'old') {
      pending.resolve();
      await release.promise;
    }
    const start = cursor ? PAGE : 0;
    const items = Array.from({ length: PAGE }, (_, i) => track(start + i));
    if (cursor === 'fresh') items[0].title = 'After scan';
    const next = cursor ? null : cursors.length === 1 ? 'old' : 'fresh';
    await route.fulfill({ json: { items, next, total: PAGE * 2 } });
  });
  await page.goto('/tracks');
  const table = page.getByRole('table', { name: 'Tracks' });
  await expect(table).toHaveAttribute('aria-rowcount', '501');
  await table.locator('.scroller').evaluate((el) => (el.scrollTop = el.scrollHeight));
  await pending.promise;
  return { table, release: release.resolve, cursors };
}

test('ratings in both the current and incoming page survive the pending response', async ({
  page
}) => {
  const { table, release, cursors } = await pendingPage(page);
  const rating = (index: number) => table.locator(`[data-index="${index}"] .star`).last();
  await emit(
    page,
    ...[500, 501].map((id) => ({
      name: 'userdata.changed',
      data: { kind: 'track', id, rating: 5 }
    }))
  );
  await expect(rating(499)).toHaveAttribute('aria-pressed', 'true');
  release();
  await expect(table).toHaveAttribute('aria-rowcount', '1001');
  for (const index of [499, 500])
    await expect(rating(index)).toHaveAttribute('aria-pressed', 'true');
  expect(cursors).toEqual([null, 'old']);
});

test('a failed scan cancels a stale cursor and resumes scrolling on the new chain', async ({
  page
}) => {
  const { table, release, cursors } = await pendingPage(page);
  const aborted = page.waitForEvent('requestfailed', (r) => r.url().includes('cursor=old'));
  try {
    await emit(
      page,
      { name: 'library.changed' },
      { name: 'job.finished', data: { kind: 'scan', id: 2, state: 'failed' } }
    );
    await expect(table.locator('[data-index="500"]')).toContainText('After scan');
    expect(cursors).toEqual([null, 'old', null, 'fresh']);
    await aborted;
  } finally {
    release();
  }
  await expect(table).toHaveAttribute('aria-rowcount', '1001');
});

test.describe('library access', () => {
  test.use({ expectedErrors: [/status of 404/] });

  test('revocation removes previous rows and their actions while access is being checked', async ({
    page,
    request
  }) => {
    await newUser(page, 'tracks-revoked');
    const denied: string[] = [];
    page.on('response', (response) => {
      if (response.status() === 403) denied.push(new URL(response.url()).pathname);
    });
    const { id } = await (await page.request.get('/api/auth/me')).json();
    await signIn({ request });
    const connected = page.waitForResponse('**/api/events');
    await page.goto('/tracks');
    const table = page.getByRole('table', { name: 'Tracks' });
    await table.getByRole('row').nth(1).getByRole('checkbox').click();
    const bar = page.getByRole('group', { name: 'Actions on the selected tracks' });
    await expect(bar).toBeVisible();
    await connected;
    const release = Promise.withResolvers<void>();
    const pending = Promise.withResolvers<void>();
    await page.route('**/api/auth/me', async (route) => {
      pending.resolve();
      await release.promise;
      await route.continue();
    });
    try {
      const changed = await request.patch(`/api/admin/users/${id}`, {
        headers: { 'sec-fetch-site': 'same-origin' },
        data: { libraries: { music: false, audiobooks: true, radio: true } }
      });
      expect(changed.status()).toBe(204);
      await pending.promise;
      await expect(table).toHaveCount(0);
      await expect(bar).toHaveCount(0);
      await expect(page.getByRole('main').getByRole('button', { name: 'Play' })).toHaveCount(0);
    } finally {
      release.resolve();
    }
    await expect(page.getByRole('link', { name: 'Tracks', exact: true })).toHaveCount(0);
    await expect(table).toHaveCount(0);
    await expect(bar).toHaveCount(0);
    await expect(
      page.getByRole('heading', { name: 'You have no access to this library.' })
    ).toBeVisible();
    expect(denied).toEqual([]);
    await checkA11y(page);
    const granted = await request.patch(`/api/admin/users/${id}`, {
      headers: { 'sec-fetch-site': 'same-origin' },
      data: { libraries: { music: true, audiobooks: true, radio: true } }
    });
    expect(granted.status()).toBe(204);
    await expect(table).toBeVisible();
  });
});

test('a late PUT response leaves a newer rating from another session in place', async ({
  page
}) => {
  const { table, release, cursors } = await pendingPage(page);
  release();
  await expect(table).toHaveAttribute('aria-rowcount', '1001');
  const stars = table.locator('[data-index="499"] .star');
  await page.route('**/api/ratings/track/500', async (route) => {
    expect(route.request().postDataJSON()).toEqual({ rating: 2 });
    await emit(
      page,
      { name: 'userdata.changed', data: { kind: 'track', id: 500, rating: 2 } },
      { name: 'userdata.changed', data: { kind: 'track', id: 500, rating: 5 } }
    );
    await route.fulfill({ status: 204 });
  });
  const reply = page.waitForResponse('**/api/ratings/track/500');
  await stars.nth(1).click();
  expect((await reply).status()).toBe(204);
  await expect(stars.last()).toHaveAttribute('aria-pressed', 'true');
  expect(cursors).toEqual([null, 'old']);
});
