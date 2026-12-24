import type { Page } from '@playwright/test';
import { newUser } from './accounts';
import { checkA11y, expect, signIn, test } from './fixtures';
import { trackId } from './library';

test.use({ expectedErrors: [/status of 404/] });

const headers = { 'sec-fetch-site': 'same-origin' };
const chips = (page: Page) => page.getByRole('group', { name: 'Filter by status' });

function trackRequests(page: Page) {
  const sent: Record<string, string>[] = [];
  page.on('request', (request) => {
    const url = new URL(request.url());
    const { pathname, searchParams } = url;
    if (pathname !== '/api/tracks' && pathname !== '/api/tracks/count') return;
    const record = Object.fromEntries(searchParams);
    delete record.order;
    if (pathname === '/api/tracks/count') record.path = pathname;
    sent.push(record);
  });
  return () => sent.splice(0);
}

for (const role of ['admin', 'user', 'listener'] as const) {
  test(`requests only visible track counts for role ${role}, with and without a filter`, async ({
    page
  }) => {
    await newUser(page, 'track-counts', role);
    const id = await trackId(page, 'Lungo');
    if (role !== 'listener') {
      expect((await page.request.put('/api/favorites/track/' + id, { headers })).ok()).toBe(true);
    }
    const take = trackRequests(page);
    const status = chips(page);
    await page.goto('/tracks');
    const header = page.locator('dt', { hasText: 'Favorites' }).locator('+ dd');
    for (const quality of [undefined, 'lossy']) {
      if (quality) {
        await page.getByRole('combobox', { name: /^Quality/ }).click();
        await page.getByRole('option', { name: 'Lossy' }).click();
      }
      const answer = await page.request.get(
        '/api/tracks?limit=1' + (quality ? '&quality=lossy' : '')
      );
      const { total } = await answer.json();
      await expect(status.getByRole('button', { name: /^All/ })).toHaveText('All ' + total);
      await expect(status.getByRole('button', { name: /^Never played/ })).toHaveText(
        'Never played ' + total
      );
      await expect(status.getByRole('button', { name: /^Disabled/ })).toHaveText('Disabled 0');
      if (role !== 'listener') {
        await expect(status.getByRole('button', { name: /^Favorites/ })).toHaveText(
          quality ? 'Favorites 0' : 'Favorites 1'
        );
        await expect(status.getByRole('button', { name: /^Rated/ })).toHaveText('Rated 0');
        await expect(header).toHaveText('1');
      } else {
        await expect(header).toHaveCount(0);
        await expect(status.getByRole('button', { name: /^(Favorites|Rated)/ })).toHaveCount(0);
      }
      const requests = take();
      const filter = quality ? { quality } : {};
      const counts = [
        { unplayed: 'true' },
        { disabled: 'true' },
        ...(role !== 'listener' ? [{ favorites: 'true' }, { min_rating: '1' }] : [])
      ];
      expect(requests).toHaveLength(counts.length + 1);
      expect(requests).toEqual(
        expect.arrayContaining([
          { ...filter, sort: 'artist', limit: '500' },
          ...counts.map((count) => ({ ...filter, ...count, path: '/api/tracks/count' }))
        ])
      );
    }
    await checkA11y(page);
  });
}

test('removing the active favorite updates both counts without reloading the list', async ({
  page
}) => {
  await newUser(page, 'count-change');
  const id = await trackId(page, 'Lungo');
  const path = '/api/favorites/track/' + id;
  expect((await page.request.put(path, { headers })).ok()).toBe(true);
  const connected = page.waitForResponse('**/api/events');
  await page.goto('/tracks');
  await connected;
  const favorites = chips(page).getByRole('button', { name: /^Favorites/ });
  await expect(favorites).toHaveText('Favorites 1');
  await favorites.click();
  const table = page.getByRole('table', { name: 'Tracks' });
  await expect(table).toHaveAttribute('aria-rowcount', '2');
  const take = trackRequests(page);
  expect((await page.request.delete(path, { headers })).ok()).toBe(true);
  await expect(favorites).toHaveText('Favorites 0');
  await expect(page.locator('dt', { hasText: 'Favorites' }).locator('+ dd')).toHaveText('0');
  await expect(table).toHaveAttribute('aria-rowcount', '2');
  expect(take()).toEqual([{ favorites: 'true', path: '/api/tracks/count' }]);
  await checkA11y(page);
});

test('a change to listener drops an active rating sort and favorites filter', async ({
  page,
  request
}) => {
  await newUser(page, 'count-role');
  const me = await (await page.request.get('/api/auth/me')).json();
  const id = await trackId(page, 'Lungo');
  expect((await page.request.put('/api/favorites/track/' + id, { headers })).ok()).toBe(true);
  const connected = page.waitForResponse('**/api/events');
  await page.goto('/tracks');
  await connected;
  await page.getByRole('button', { name: /^Sort by your rating,/ }).click();
  const table = page.getByRole('table', { name: 'Tracks' });
  await expect(table.getByRole('columnheader', { name: /^Sort by your rating,/ })).toHaveAttribute(
    'aria-sort',
    'descending'
  );
  await chips(page)
    .getByRole('button', { name: /^Favorites/ })
    .click();
  await expect(table).toHaveAttribute('aria-rowcount', '2');
  await signIn({ request });
  const take = trackRequests(page);
  const change = async (role: 'listener' | 'user') => {
    const response = await request.patch('/api/admin/users/' + me.id, { headers, data: { role } });
    expect(response.status()).toBe(204);
  };
  await change('listener');
  await expect(chips(page).getByRole('button', { name: /^(Favorites|Rated)/ })).toHaveCount(0);
  await expect(chips(page).getByRole('button', { name: /^All/ })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  await expect(table.getByRole('columnheader').nth(2)).toHaveAttribute('aria-sort', 'ascending');
  await expect(table.getByRole('row').nth(2)).toBeVisible();
  await checkA11y(page);
  const requests = take();
  expect(requests).toHaveLength(3);
  expect(requests).toEqual(
    expect.arrayContaining([
      { sort: 'artist', limit: '500' },
      { unplayed: 'true', path: '/api/tracks/count' },
      { disabled: 'true', path: '/api/tracks/count' }
    ])
  );
  await change('user');
  await expect(chips(page).getByRole('button', { name: /^Favorites/ })).toHaveText('Favorites 1');
  await expect(chips(page).getByRole('button', { name: /^All/ })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
});

test('an edit during a filtered first page supersedes its older total', async ({ page }) => {
  await newUser(page, 'count-race');
  const id = await trackId(page, 'Lungo');
  const path = '/api/favorites/track/' + id;
  expect((await page.request.put(path, { headers })).ok()).toBe(true);
  const connected = page.waitForResponse('**/api/events');
  await page.goto('/tracks');
  await connected;
  const favorites = chips(page).getByRole('button', { name: /^Favorites/ });
  await expect(favorites).toHaveText('Favorites 1');
  await favorites.click();
  const table = page.getByRole('table', { name: 'Tracks' });
  await expect(table).toHaveAttribute('aria-rowcount', '2');
  const loaded = Promise.withResolvers<void>();
  const resume = Promise.withResolvers<void>();
  await page.route(
    (url) =>
      url.pathname === '/api/tracks' &&
      url.searchParams.get('quality') === 'lossless' &&
      url.searchParams.get('limit') === '500',
    async (route) => {
      const response = await route.fetch();
      loaded.resolve();
      await resume.promise;
      await route.fulfill({ response });
    }
  );
  const take = trackRequests(page);
  await page.getByRole('combobox', { name: /^Quality/ }).click();
  await page.getByRole('option', { name: 'Lossless' }).click();
  try {
    await loaded.promise;
    expect(take().filter((q) => q.favorites)).toEqual([
      { quality: 'lossless', favorites: 'true', sort: 'artist', limit: '500' }
    ]);
    expect((await page.request.delete(path, { headers })).ok()).toBe(true);
    await expect(page.locator('dt', { hasText: 'Favorites' }).locator('+ dd')).toHaveText('0');
  } finally {
    resume.resolve();
  }
  await expect(table).toHaveAttribute('aria-rowcount', '2');
  await expect(favorites).toHaveText('Favorites 0');
  await checkA11y(page);
  expect(take().filter((q) => q.favorites)).toHaveLength(2);
});

test('selection suspends hidden counts and reveals the updated rating when cleared', async ({
  page
}) => {
  await newUser(page, 'count-hidden');
  const id = await trackId(page, 'Lungo');
  const connected = page.waitForResponse('**/api/events');
  await page.goto('/tracks');
  await connected;
  const rated = chips(page).getByRole('button', { name: /^Rated/ });
  await expect(rated).toHaveText('Rated 0');
  await page
    .getByRole('table', { name: 'Tracks' })
    .getByRole('row')
    .nth(1)
    .getByRole('checkbox')
    .click();
  await expect(chips(page)).toHaveCount(0);
  const take = trackRequests(page);
  expect(
    (await page.request.put('/api/ratings/track/' + id, { headers, data: { rating: 3 } })).ok()
  ).toBe(true);
  expect((await page.request.put('/api/favorites/track/' + id, { headers })).ok()).toBe(true);
  await expect(page.locator('dt', { hasText: 'Favorites' }).locator('+ dd')).toHaveText('1');
  expect(take()).toEqual([{ favorites: 'true', path: '/api/tracks/count' }]);
  await page.getByRole('button', { name: 'Clear the selection' }).click();
  await expect(rated).toHaveText('Rated 1');
  await checkA11y(page);
  expect(take()).toEqual([{ min_rating: '1', path: '/api/tracks/count' }]);
});

test('a genre with an active status reuses the genre size and a zero first page', async ({
  page
}) => {
  await newUser(page, 'count-genre');
  await trackId(page, 'Lungo');
  const [genre] = await (await page.request.get('/api/genres')).json();
  await page.goto('/tracks');
  const disabled = chips(page).getByRole('button', { name: /^Disabled/ });
  await expect(disabled).toHaveText('Disabled 0');
  await disabled.click();
  await expect(page.getByText('No tracks match these filters.')).toBeVisible();
  const take = trackRequests(page);
  await page.getByRole('combobox', { name: /^Genre/ }).click();
  await page.getByRole('option', { name: genre.name, exact: true }).click();
  await expect(chips(page).getByRole('button', { name: /^All/ })).toHaveText(
    'All ' + genre.track_count
  );
  await expect(disabled).toHaveText('Disabled 0');
  await expect(chips(page).getByRole('button', { name: /^Never played/ })).toHaveText(
    'Never played ' + genre.track_count
  );
  await checkA11y(page);
  const requests = take();
  expect(requests).toHaveLength(4);
  expect(requests).toEqual(
    expect.arrayContaining([
      { sort: 'artist', disabled: 'true', limit: '500', genre: String(genre.id) },
      ...[{ favorites: 'true' }, { min_rating: '1' }, { unplayed: 'true' }].map((q) => ({
        ...q,
        genre: String(genre.id),
        path: '/api/tracks/count'
      }))
    ])
  );
});

test('a play while the tab is hidden refreshes Never played when selection ends', async ({
  page
}) => {
  await newUser(page, 'count-focus');
  const id = await trackId(page, 'Lungo');
  const { total } = await (await page.request.get('/api/tracks?limit=1')).json();
  await page.goto('/tracks');
  const unplayed = chips(page).getByRole('button', { name: /^Never played/ });
  await expect(unplayed).toHaveText('Never played ' + total);
  const table = page.getByRole('table', { name: 'Tracks' });
  await table.getByRole('row').nth(1).getByRole('checkbox').click();
  await expect(chips(page)).toHaveCount(0);
  const take = trackRequests(page);
  // A second tab records a play. Unlike ratings, plays have no event stream notification.
  const visibility = (value: 'hidden' | 'visible') =>
    page.evaluate((value) => {
      Object.defineProperty(document, 'visibilityState', { configurable: true, value });
      document.dispatchEvent(new Event('visibilitychange', { bubbles: true }));
    }, value);
  await visibility('hidden');
  const play = await page.request.post('/api/plays', {
    headers,
    data: { track_id: id, played_at: Math.floor(Date.now() / 1000) - 60, listened_ms: 60000 }
  });
  expect(play.status()).toBe(204);
  const refreshed = page.waitForResponse(
    (response) => new URL(response.url()).pathname === '/api/tracks'
  );
  await visibility('visible');
  await refreshed;
  expect(take().filter((q) => q.unplayed)).toEqual([]);
  await page.getByRole('button', { name: 'Clear the selection' }).click();
  await expect(unplayed).toHaveText('Never played ' + (total - 1));
  expect(take().filter((q) => q.unplayed)).toEqual([
    { unplayed: 'true', path: '/api/tracks/count' }
  ]);
  await unplayed.click();
  await expect(table).toHaveAttribute('aria-rowcount', String(total));
  await expect(unplayed).toHaveText('Never played ' + (total - 1));
  await checkA11y(page);
});
