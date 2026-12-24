import type { Page } from '@playwright/test';
import { mute, newUser, password } from './accounts';
import { checkA11y, expect, signIn, test } from './fixtures';
import { trackId } from './library';
import { emit, trackEvents } from './track-events';
import { PAGE, track } from './track-pages';

const list = (url: URL) =>
  url.pathname === '/api/tracks' && url.searchParams.get('limit') === String(PAGE);

async function twoPages(page: Page) {
  const cursors: (string | null)[] = [];
  await page.route('**/api/images/**', (route) => route.fulfill({ status: 204 }));
  await page.route(list, (route) => {
    const cursor = new URL(route.request().url()).searchParams.get('cursor');
    cursors.push(cursor);
    const start = cursor ? PAGE : 0;
    const items = Array.from({ length: PAGE }, (_, i) => track(start + i));
    return route.fulfill({ json: { items, next: cursor ? null : 'second', total: PAGE * 2 } });
  });
  await page.goto('/tracks');
  const table = page.getByRole('table', { name: 'Tracks' });
  await expect(table).toHaveAttribute('aria-rowcount', '501');
  const box = (id: number) =>
    table.getByRole('checkbox', { name: `Select Brano ${id}`, exact: true });
  await table.locator('.scroller').evaluate((el) => (el.scrollTop = el.scrollHeight));
  await expect(table).toHaveAttribute('aria-rowcount', '1001');
  await expect(box(500)).toBeAttached();
  expect(cursors).toEqual([null, 'second']);
  return { table, box };
}

test('Shift crosses the page boundary and play queues 500 in order', async ({
  page,
  browserName
}) => {
  await newUser(page, 'tracks-range');
  await mute(page, browserName === 'firefox');
  // Serve the synthetic tone for every id. Keep the synthetic queue off the server.
  const tone = await trackId(page, 'Lungo');
  await page.route('**/api/tracks/*/stream?**', (route) => {
    const url = new URL(route.request().url());
    url.pathname = `/api/tracks/${tone}/stream`;
    return route.continue({ url: url.href });
  });
  await page.route('**/api/me/now-playing', (route) => route.fulfill({ status: 204 }));
  await page.route('**/api/me/queue', (route) =>
    route.request().method() === 'GET' ? route.continue() : route.fulfill({ status: 204 })
  );
  const { table, box } = await twoPages(page);
  await box(500).press('Space');
  await box(500).press('Shift+ArrowDown');
  await expect(box(501)).toBeFocused();
  const bar = page.getByRole('group', { name: 'Actions on the selected tracks' });
  await expect(bar).toContainText('2 tracks ·');
  await box(503).click({ modifiers: ['Shift'] });
  await expect(bar).toContainText('4 tracks ·');
  await box(503).press('Home');
  await box(2).click();
  await expect(bar).toContainText('5 tracks ·');
  await box(2).press('End');
  await expect(box(1000)).toBeFocused();
  await table
    .locator('.scroller')
    .evaluate((el) => (el.scrollTop = (el.scrollHeight - el.clientHeight) / 2));
  for (const id of [500, 501, 502, 503]) await expect(box(id)).toBeChecked();
  await checkA11y(page);
  await bar.getByRole('button', { name: 'Clear the selection' }).click();
  const play = async (name: string, start: number) => {
    const saved = page.waitForRequest(
      (r) => r.url().endsWith('/api/me/queue') && r.method() === 'PUT'
    );
    await page.getByRole('main').getByRole('button', { name, exact: true }).click();
    const ids = (await saved).postDataJSON().track_ids;
    expect(ids).toEqual(Array.from({ length: 500 }, (_, i) => start + i));
  };
  await play('Play Brano 500', 500);
  await play('Play', 1);
});

/** Keep the new first page pending until the old rows have been checked. */
async function holdPage(page: Page) {
  const pending = Promise.withResolvers<void>();
  const release = Promise.withResolvers<void>();
  await page.route(list, async (route) => {
    pending.resolve();
    await release.promise;
    const items = [{ ...track(0), title: 'Updated track' }];
    await route.fulfill({ json: { items, next: null, total: 1 } });
  });
  return async () => {
    try {
      await pending.promise;
      await expect(page.getByRole('table', { name: 'Tracks' })).toHaveCount(0);
    } finally {
      release.resolve();
    }
    await expect(page.getByRole('checkbox', { name: 'Select Updated track' })).toBeVisible();
    await expect(page.getByRole('table', { name: 'Tracks' })).toHaveAttribute('aria-rowcount', '2');
  };
}

test('returning from a filter starts a fresh list without showing obsolete pages', async ({
  page
}) => {
  await newUser(page, 'tracks-filter');
  const { table } = await twoPages(page);
  const filters = page.getByRole('group', { name: 'Filter by status' });
  await filters.getByRole('button', { name: /^Favorites/ }).click();
  await expect(table).toHaveAttribute('aria-rowcount', '501');
  const check = await holdPage(page);
  await filters.getByRole('button', { name: /^All/ }).click();
  await check();
  await checkA11y(page);
});

test('a different account in the same tab sees no previous tracks or selection', async ({
  page
}) => {
  const username = await newUser(page, 'tracks-account', 'listener');
  await signIn(page);
  const { box } = await twoPages(page);
  await box(500).click();
  const nav = page.getByRole('navigation', { name: 'Main navigation' });
  await nav.getByRole('button', { name: /Administrator/ }).click();
  await page.getByRole('menuitem', { name: 'Sign out' }).click();
  await page.getByLabel('Username').fill(username);
  await page.getByLabel('Password', { exact: true }).fill(password);
  await page.getByRole('button', { name: 'Sign in', exact: true }).click();
  const link = nav.getByRole('link', { name: 'Tracks', exact: true });
  await expect(link).toBeVisible();
  const check = await holdPage(page);
  await link.click();
  await check();
  await expect(page.getByRole('group', { name: 'Actions on the selected tracks' })).toHaveCount(0);
  await expect(page.getByRole('button', { name: /^Sort by your rating,/ })).toHaveCount(0);
  await checkA11y(page);
});

for (const reason of ['library change', 'reconnect']) {
  test(`a ${reason} follows the fresh cursor and keeps the selected id across pages`, async ({
    page
  }) => {
    await newUser(page, 'tracks-cursor');
    await trackEvents(page);
    const connected = page.waitForResponse('**/api/events');
    const { table, box } = await twoPages(page);
    await box(500).click();
    const cursors: (string | null)[] = [];
    await page.route(list, (route) => {
      const cursor = new URL(route.request().url()).searchParams.get('cursor');
      cursors.push(cursor);
      // Swap rows 500 and 501, which moves the selection across the page boundary.
      const items = Array.from({ length: PAGE }, (_, i) => {
        const index = i + (cursor ? PAGE : 0);
        return track(index === PAGE ? PAGE - 1 : index === PAGE - 1 ? PAGE : index);
      });
      return route.fulfill({ json: { items, next: cursor ? null : 'new', total: PAGE * 2 } });
    });
    await connected;
    await emit(page, { name: reason === 'reconnect' ? 'error' : 'library.changed' });
    await expect(table.locator('[data-index="500"]')).toContainText('Brano 500');
    await expect(table.locator('[data-index="499"]')).toContainText('Brano 501');
    await expect(box(500)).toBeChecked();
    await expect(box(501)).not.toBeChecked();
    await box(500).press('Shift+ArrowDown');
    await expect(box(502)).toBeChecked();
    await expect(box(500)).toBeChecked();
    await expect(box(501)).not.toBeChecked();
    await expect(table).toHaveAttribute('aria-rowcount', '1001');
    expect(cursors).toEqual([null, 'new']);
  });
}

test('a rating moving past the cursor keeps one row and the next distinct selection', async ({
  page
}) => {
  await newUser(page, 'tracks-moving');
  await trackEvents(page);
  await page.route('**/api/images/**', (route) => route.fulfill({ status: 204 }));
  const cursors: (string | null)[] = [];
  const first = Array.from({ length: PAGE }, (_, i) => ({
    ...track(i),
    rating: i === PAGE - 1 ? 4 : 5
  }));
  await page.route(list, (route) => {
    const params = new URL(route.request().url()).searchParams;
    const cursor = params.get('cursor');
    if (params.get('sort') === 'rating') {
      expect(params.get('order')).toBe('desc');
      cursors.push(cursor);
    }
    // A now sorts after the last four-star row. The next page contains only A.
    const items = !cursor ? first : [{ ...track(cursor === 'repeat' ? 498 : 500), rating: 1 }];
    const next = !cursor ? 'repeat' : cursor === 'repeat' ? 'last' : null;
    return route.fulfill({ json: { items, next, total: PAGE + 1 } });
  });
  const connected = page.waitForResponse('**/api/events');
  await page.goto('/tracks');
  const table = page.getByRole('table', { name: 'Tracks' });
  await expect(table).toHaveAttribute('aria-rowcount', '501');
  await table.getByRole('button', { name: /^Sort by your rating,/ }).click();
  await connected;
  await expect.poll(() => cursors).toEqual([null]);
  await expect(table).toHaveAttribute('aria-rowcount', '501');
  const rate = (rating: number) =>
    emit(page, { name: 'userdata.changed', data: { kind: 'track', id: 499, rating } });
  await rate(1);
  await table.locator('.scroller').evaluate((el) => (el.scrollTop = el.scrollHeight));
  const box = (id: number) =>
    table.getByRole('checkbox', { name: `Select Brano ${id}`, exact: true });
  await expect(box(501)).toBeAttached();
  await expect(table).toHaveAttribute('aria-rowcount', '502');
  await expect(box(499)).toHaveCount(1);
  await rate(2);
  await expect(table.locator('[data-index="498"] .star').nth(1)).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  const disabled: number[] = [];
  await page.route('**/api/disabled-tracks/*', (route) => {
    disabled.push(Number(route.request().url().split('/').at(-1)));
    return route.fulfill({ status: 204 });
  });
  await box(499).press('Space');
  await expect(box(499)).toBeChecked();
  await box(499).press('End');
  await expect(box(501)).toBeFocused();
  await box(501).press('Space');
  await expect(box(501)).toBeChecked();
  await page.getByRole('button', { name: 'Disable', exact: true }).click();
  await expect(page.getByText('2 tracks disabled')).toBeVisible();
  expect(disabled.sort()).toEqual([499, 501]);
  expect(cursors).toEqual([null, 'repeat', 'last']);
});
