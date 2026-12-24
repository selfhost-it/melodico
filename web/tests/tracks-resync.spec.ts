import type { APIRequestContext, Page } from '@playwright/test';
import { newUser } from './accounts';
import { checkA11y, expect, signIn, test } from './fixtures';
import { hold } from './long-lists';
import { emit, trackEvents } from './track-events';
import { PAGE, track } from './track-pages';

test.use({ expectedErrors: [/status of 404/] });

const headers = { 'sec-fetch-site': 'same-origin' };
const deniedMessage = 'You have no access to this library.';
const forbidden = (page: Page) => page.getByRole('heading', { name: deniedMessage });

async function account(page: Page, request: APIRequestContext) {
  await newUser(page, 'tracks-gap');
  const { id } = await (await page.request.get('/api/auth/me')).json();
  await signIn({ request });
  return async (music: boolean) => {
    const changed = await request.patch(`/api/admin/users/${id}`, {
      headers,
      data: { libraries: { music, audiobooks: true, radio: true } }
    });
    expect(changed.status()).toBe(204);
  };
}

for (const timing of ['reply during reload', 'reply after reload', 'commit after reload']) {
  test(`a lost rating echo and a PUT ${timing} leave the latest server value`, async ({ page }) => {
    await newUser(page, 'tracks-put');
    await trackEvents(page);
    const connected = page.waitForResponse('**/api/events');
    const pending = Promise.withResolvers<void>();
    const reply = Promise.withResolvers<void>();
    const reloading = Promise.withResolvers<void>();
    const resume = Promise.withResolvers<void>();
    let rating = 1;
    let reads = 0;
    await page.route('**/api/ratings/track/1', async (route) => {
      expect(route.request().postDataJSON()).toEqual({ rating: 2 });
      pending.resolve();
      await reply.promise;
      if (timing === 'commit after reload') rating = 2;
      await route.fulfill({ status: 204 });
    });
    await page.route(
      (url) => url.pathname === '/api/tracks' && url.searchParams.get('limit') === String(PAGE),
      async (route) => {
        const items = [{ ...track(0), disabled: false, rating, title: `Version ${++reads}` }];
        if (reads === 2) {
          reloading.resolve();
          if (timing === 'reply during reload') await resume.promise;
        }
        await route.fulfill({ json: { items, total: 1, next: null } });
      }
    );
    await page.goto('/tracks');
    await connected;
    const row = page.locator('[data-index="0"]');
    const stars = row.locator('.star');
    await expect(stars.first()).toBeVisible();
    await emit(page, { name: 'error' });
    await stars.nth(1).click();
    await pending.promise;
    // The local write and a newer remote write may both commit in the gap.
    rating = 5;
    await reloading.promise;
    if (timing !== 'reply during reload') {
      await expect(row).toContainText('Version 2');
      await expect(stars.last()).toHaveAttribute('aria-pressed', 'true');
    }
    const response = page.waitForResponse('**/api/ratings/track/1');
    reply.resolve();
    await response;
    resume.resolve();
    await expect(row).toContainText('Version 3');
    await expect(stars.nth(rating - 1)).toHaveAttribute('aria-pressed', 'true');
  });
}

test.describe('first connection failure', () => {
  // Firefox reports the intentional 204 response to the EventSource in the console.
  test.use({
    expectedErrors: [/status of 404|Firefox can’t establish a connection.*\/api\/events/]
  });

  test('even a failed first stream can miss revocation before the first open', async ({
    page,
    request
  }) => {
    const grant = await account(page, request);
    const fail = Promise.withResolvers<void>();
    const retry = Promise.withResolvers<void>();
    const resume = Promise.withResolvers<void>();
    let first = true;
    await page.route('**/api/events', async (route) => {
      if (first) {
        first = false;
        await fail.promise;
        return route.fulfill({ status: 204 });
      }
      // WebKit can skip the 204 response event. Hold the retry before the server
      // can send any rights changes or the client can start its reconnect check.
      retry.resolve();
      await resume.promise;
      await route.continue();
    });
    await page.goto('/tracks');
    const table = page.getByRole('table', { name: 'Tracks' });
    const counts: string[] = [];
    const denied: string[] = [];
    try {
      await expect(table).toBeVisible();
      await expect(page.getByRole('button', { name: /^Rated/ })).toHaveText('Rated 0');
      fail.resolve();
      await retry.promise;
      page.on('request', (req) => {
        if (new URL(req.url()).pathname === '/api/tracks/count') counts.push(req.url());
      });
      page.on('response', (res) => {
        if (res.status() === 403) denied.push(res.url());
      });
      await grant(false);
    } finally {
      resume.resolve();
    }
    await expect(forbidden(page)).toBeVisible();
    await expect(table).toHaveCount(0);
    await checkA11y(page);
    expect(counts).toEqual([]);
    expect(denied).toEqual([]);
  });
});

for (const overlay of ['context menu', 'row menu', 'playlist dialog']) {
  test(`a reconnect hides the open ${overlay} while checking access`, async ({ page, request }) => {
    const grant = await account(page, request);
    await trackEvents(page);
    const connected = page.waitForResponse('**/api/events');
    await page.goto('/tracks');
    const row = page.getByRole('table', { name: 'Tracks' }).getByRole('row').nth(1);
    await connected;
    if (overlay === 'playlist dialog') {
      await row.getByRole('checkbox').click();
      await page.getByRole('button', { name: 'Add to playlist' }).click();
      await page.getByRole('menuitem', { name: /^New playlist with these tracks/ }).click();
    } else if (overlay === 'row menu') {
      await row.getByRole('button', { name: /^More actions for/ }).click();
    } else await row.click({ button: 'right' });
    const panel = page.getByRole(overlay === 'playlist dialog' ? 'dialog' : 'menu');
    await expect(panel).toBeVisible();
    // The menu loads its own lazy cover. Wait for the synthetic library's
    // missing image before revoking access during the stream gap.
    await expect(panel.locator('img')).toHaveCount(0);
    const denied: string[] = [];
    page.on('response', (response) => {
      if (response.status() === 403) denied.push(new URL(response.url()).pathname);
    });
    const release = Promise.withResolvers<void>();
    await page.route('**/api/auth/me', async (route) => {
      await release.promise;
      await route.continue();
    });
    try {
      await emit(page, { name: 'error' });
      await grant(false);
      await expect(row).toBeHidden();
      await expect(panel).toBeHidden();
    } finally {
      release.resolve();
    }
    await expect(forbidden(page)).toBeVisible();
    await expect(panel).toBeHidden();
    expect(denied).toEqual([]);
  });
}

test('revoking Music on a playlist replaces the detail and restoring access reloads it', async ({
  page,
  request
}) => {
  const grant = await account(page, request);
  const made = await page.request.post('/api/playlists', { data: { name: 'Evening' }, headers });
  expect(made.status()).toBe(201);
  const { id } = await made.json();
  const connected = page.waitForResponse('**/api/events');
  await page.goto(`/playlists/${id}`);
  const heading = page.getByRole('heading', { name: 'Evening', level: 1 });
  await expect(heading).toBeVisible();
  await connected;
  await grant(false);
  await expect(heading).toBeHidden();
  await expect(forbidden(page)).toBeVisible();
  await checkA11y(page);
  await grant(true);
  await expect(heading).toBeVisible();
});

// WebKit can deliver a native online event even while the test is simulating
// an outage. Let only the matching simulated online event end that outage.
function goOffline(page: Page) {
  return page.evaluate(() => {
    const resume = (event: Event) => {
      if (event.isTrusted) event.stopImmediatePropagation();
      else window.removeEventListener('online', resume, true);
    };
    window.addEventListener('online', resume, true);
    window.dispatchEvent(new Event('offline'));
  });
}

test('a stream gap keeps tracks and menus hidden when the account check starts offline', async ({
  page,
  request
}) => {
  const grant = await account(page, request);
  const made = await page.request.post('/api/playlists', { data: { name: 'Evening' }, headers });
  expect(made.status()).toBe(201);
  const { id } = await made.json();
  await trackEvents(page, id);
  const connected = page.waitForResponse('**/api/events');
  await page.goto('/tracks');
  const table = page.getByRole('table', { name: 'Tracks' });
  await connected;
  await table.getByRole('row').nth(1).click({ button: 'right' });
  const panel = page.getByRole('menu');
  await expect(panel).toBeVisible();
  await expect(panel.locator('img')).toHaveCount(0);
  await page.getByRole('menuitem', { name: /^Add to playlist/ }).click();
  const choice = page.getByRole('menuitemcheckbox', { name: /^Evening/ });
  await expect(choice).toBeEnabled();
  const denied: string[] = [];
  page.on('response', (response) => {
    if (response.status() === 403) denied.push(new URL(response.url()).pathname);
  });
  const reads: string[] = [];
  page.on('request', (req) => {
    const { pathname } = new URL(req.url());
    if (pathname.startsWith('/api/playlists')) reads.push(pathname);
  });
  const checking = Promise.withResolvers<void>();
  const release = Promise.withResolvers<void>();
  let checks = 0;
  await page.route('**/api/auth/me', async (route) => {
    // The stream first probes for sign-out. Gate the actual account query.
    if (++checks === 1) return route.continue();
    checking.resolve();
    await release.promise;
    await route.continue();
  });
  try {
    // Let the SSE transport reconnect while the query manager is still offline.
    await goOffline(page);
    const reopened = page.waitForResponse('**/api/events');
    await emit(page, { name: 'error' });
    await grant(false);
    await reopened;
    await expect(page.locator('#track-overlays')).toHaveAttribute('inert', '');
    await expect(table).toBeHidden();
    await expect(panel).toBeHidden();
    await expect(choice).toBeHidden();
    await page.evaluate(() => window.dispatchEvent(new Event('online')));
    await checking.promise;
    await emit(page, { name: 'playlist.changed', data: { id } });
    await expect(table).toBeHidden();
    await expect(choice).toBeHidden();
  } finally {
    release.resolve();
  }
  await expect(forbidden(page)).toBeVisible();
  await expect(table).toHaveCount(0);
  expect(reads).toEqual([]);
  expect(denied).toEqual([]);
});

test.describe('offline retry', () => {
  test.use({ expectedErrors: [/status of 503/] });

  for (const revoked of [true, false]) {
    const access = revoked ? 'revoked' : 'retained';
    test(`a paused retry hides an open cover dialog until access is ${access}`, async ({
      page,
      request
    }) => {
      const grant = await account(page, request);
      const made = await page.request.post('/api/playlists', {
        data: { name: 'Evening' },
        headers
      });
      const { id } = await made.json();
      await trackEvents(page, id);
      await page.clock.install();
      const connected = page.waitForResponse('**/api/events');
      await page.goto(`/playlists/${id}`);
      const heading = page.getByRole('heading', { name: 'Evening', level: 1 });
      await connected;
      await page.getByRole('button', { name: 'Change cover' }).click();
      const panel = page.getByRole('dialog', { name: 'Playlist cover' });
      await expect(panel.getByRole('radiogroup')).toBeVisible();
      const requests: string[] = [];
      let checks = 0;
      page.on('request', (req) => {
        const { pathname } = new URL(req.url());
        if (pathname === '/api/auth/me') checks++;
        if (pathname.startsWith('/api/playlists')) requests.push(pathname);
      });
      const started = Promise.withResolvers<void>();
      const fail = Promise.withResolvers<void>();
      await page.route(
        '**/api/auth/me',
        async (route) => {
          started.resolve();
          await fail.promise;
          await route.fulfill({ status: 503 });
        },
        { times: 1 }
      );
      const failed = page.waitForResponse('**/api/auth/me');
      try {
        if (revoked) await grant(false);
        else await emit(page, { name: 'rights.changed' });
        await started.promise;
        await expect(heading).toBeHidden();
        await expect(panel).toBeHidden();
        await goOffline(page);
      } finally {
        fail.resolve();
      }
      await (await failed).finished();
      // Advance past the first retry delay. Its request waits for the online event.
      await page.clock.runFor(2000);
      await expect(heading).toBeHidden();
      await expect(panel).toBeHidden();
      await page.evaluate(() => window.dispatchEvent(new Event('online')));
      if (revoked) {
        await expect(forbidden(page)).toBeVisible();
        await expect(panel).toHaveCount(0);
        expect(requests).toEqual([]);
      } else {
        await expect(heading).toBeVisible();
        await expect(panel.getByRole('radiogroup')).toBeVisible();
        await expect
          .poll(() => requests.filter((path) => path.endsWith('/covers')))
          .toHaveLength(1);
        await checkA11y(page);
        expect(requests.sort()).toEqual([
          '/api/playlists',
          `/api/playlists/${id}`,
          `/api/playlists/${id}/covers`
        ]);
      }
      expect(checks).toBe(2);
    });
  }
});

test('revocation cancels the playlist refresh and membership check of an open submenu', async ({
  page,
  request
}) => {
  const grant = await account(page, request);
  const made = await page.request.post('/api/playlists', { data: { name: 'Evening' }, headers });
  const { id } = await made.json();
  const connected = page.waitForResponse('**/api/events');
  const sidebar = page.waitForResponse('**/api/playlists');
  await page.goto('/tracks');
  const row = page.getByRole('table', { name: 'Tracks' }).getByRole('row').nth(1);
  await connected;
  await (await sidebar).finished();
  await row.click({ button: 'right' });
  await expect(page.getByRole('menu').locator('img')).toHaveCount(0);
  // The submenu uses the cached list for membership while refreshing it in parallel.
  const paths = ['/api/playlists', `/api/playlists/${id}`];
  const releases = await Promise.all(paths.map((path) => hold(page, `**${path}`)));
  const pending = paths.map((path) => page.waitForRequest(`**${path}`));
  const aborted: string[] = [];
  page.on('requestfailed', (req) => {
    const path = new URL(req.url()).pathname;
    if (paths.includes(path)) aborted.push(path);
  });
  try {
    await page.getByRole('menuitem', { name: /^Add to playlist/ }).click();
    await Promise.all(pending);
    await grant(false);
    await expect(forbidden(page)).toBeVisible();
  } finally {
    for (const release of releases) release();
  }
  await expect.poll(() => aborted.sort()).toEqual(paths);
  // Only the page heading should announce the loss of access.
  expect(await page.getByText(deniedMessage, { exact: true }).count()).toBe(1);
});
