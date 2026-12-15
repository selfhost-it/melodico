import type { Page } from '@playwright/test';
import { newUser, signInAs } from './accounts';
import { checkA11y, expect, signIn, test } from './fixtures';

// The event stream of a window and the sessions of its user.
test.use({ locale: 'it-IT' });

const headers = { 'sec-fetch-site': 'same-origin' };

const online = (page: Page) =>
  page
    .getByRole('navigation', { name: 'Navigazione principale' })
    .getByText('Server online', { exact: true });

test.describe('an ended session', () => {
  // The browser reports the 401 of the ended session and the stream it cuts, and fails to connect the
  // stream again before the window asks for the session.
  test.use({
    expectedErrors: [
      /status of 401|Failed to load|ERR_|NS_ERROR|failed|Failed|establish a connection.*\/api\/events/
    ]
  });

  test('a window whose sessions an admin ends opens the sign-in page by itself', async ({
    page,
    playwright,
    baseURL
  }) => {
    const username = await newUser(page, 'revocata');
    await page.goto('/albums');
    await expect(online(page)).toBeVisible();

    const admin = { request: await playwright.request.newContext({ baseURL }) };
    await signIn(admin);
    const list = await admin.request.get('/api/admin/users', { headers });
    const { users } = (await list.json()) as { users: { id: number; username: string }[] };
    const id = users.find((user) => user.username === username)?.id;
    const ended = await admin.request.post(`/api/admin/users/${id}/logout-all`, { headers });
    expect(ended.status()).toBe(200);
    await admin.request.post('/api/auth/logout', { headers });
    await admin.request.dispose();

    // Nobody touches the window.
    await expect(page).toHaveURL(/\/login\?next=%2Falbums$/, { timeout: 5000 });
    await expect(page.getByRole('heading', { level: 1, name: 'Accedi' })).toBeVisible();
    await checkA11y(page);
  });
});

test('signing out in one window leaves the event stream of another alone', async ({
  page,
  playwright,
  baseURL
}) => {
  const username = await newUser(page, 'due-finestre');
  const streams: string[] = [];
  page.on('request', (request) => {
    if (new URL(request.url()).pathname === '/api/events') streams.push(request.url());
  });
  await page.goto('/albums');
  await expect(online(page)).toBeVisible();
  expect(streams).toHaveLength(1);

  const other = { request: await playwright.request.newContext({ baseURL }) };
  await signInAs(other, username);
  expect((await other.request.post('/api/auth/logout', { headers })).status()).toBe(204);
  await other.request.dispose();

  // A stream cut by the sign-out would connect again after 1 s.
  await page.waitForTimeout(2500);
  expect(streams).toHaveLength(1);
  await expect(online(page)).toBeVisible();
  await checkA11y(page);
});
