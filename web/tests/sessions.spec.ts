import { newUser, signInAs } from './accounts';
import { checkA11y, expect, signIn, test } from './fixtures';
import { removesInTurn } from './row-focus';

// The event stream of a window and the sessions of its user.
test.use({ locale: 'it-IT' });

const headers = { 'sec-fetch-site': 'same-origin' };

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
    const online = page.waitForResponse('**/api/events');
    await page.goto('/albums');
    expect((await online).ok()).toBe(true);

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
    await expect(page).toHaveURL(/\/login\?next=%2Falbums$/);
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
  const online = page.waitForResponse('**/api/events');
  await page.goto('/albums');
  expect((await online).ok()).toBe(true);
  expect(streams).toHaveLength(1);

  const other = { request: await playwright.request.newContext({ baseURL }) };
  await signInAs(other, username);
  expect((await other.request.post('/api/auth/logout', { headers })).status()).toBe(204);
  await other.request.dispose();

  // A stream cut by the sign-out would connect again after 1 s.
  await page.waitForTimeout(2500);
  expect(streams).toHaveLength(1);
  await expect(page).toHaveURL(/\/albums$/);
  await checkA11y(page);
});

test('a session shows its device, network and activity, and another one is ended', async ({
  page
}) => {
  await newUser(page, 'session-list');
  // The page's clock stops at noon: "3 giorni fa" counts calendar days, so a run across midnight
  // or a daylight saving change would read "4 giorni fa".
  const noon = new Date();
  noon.setHours(12, 0, 0, 0);
  await page.clock.setFixedTime(noon);
  const now = Math.floor(noon.getTime() / 1000);
  const session = { kind: 'session', auth_method: 'password', created_at: now - 9_000_000 };
  await page.route('**/api/me/sessions', (route) =>
    route.fulfill({
      json: [
        {
          ...session,
          id: 'a',
          device: 'Firefox · Linux',
          ip: '192.168.1.20',
          place: 'home',
          current: true,
          mobile: false,
          last_seen_at: now
        },
        {
          ...session,
          id: 'b',
          device: 'Safari · iOS',
          ip: '203.0.113.7',
          place: 'away',
          current: false,
          mobile: true,
          last_seen_at: now - 3 * 86_400
        },
        {
          kind: 'app_key',
          auth_method: 'app_key',
          id: 9,
          device: 'Symfonium · telefono',
          current: false,
          mobile: false,
          created_at: now
        }
      ]
    })
  );
  let ended: string | undefined;
  await page.route('**/api/me/sessions/b', (route) => {
    ended = route.request().method();
    return route.fulfill({ status: 204 });
  });
  await page.goto('/settings/preferences');
  const panel = page.getByRole('region', { name: 'Sessioni' });
  const rows = panel.getByRole('listitem');
  await expect(rows).toHaveCount(2);
  await expect(rows.nth(0)).toContainText('Questo dispositivo · Rete di casa · 192.168.1.20');
  await expect(rows.nth(0)).toContainText('Ora');
  await expect(rows.nth(0).getByRole('button')).toHaveCount(0);
  await expect(rows.nth(1)).toContainText('Fuori casa · 203.0.113.7');
  await expect(rows.nth(1)).toContainText('3 giorni fa');
  await checkA11y(page);
  await rows.nth(1).getByRole('button', { name: 'Disconnetti Safari · iOS' }).click();
  await expect(page.getByText('Disconnesso: Safari · iOS.')).toBeVisible();
  expect(ended).toBe('DELETE');
});

test('after a session is ended the focus goes to the next row', async ({
  page,
  playwright,
  baseURL
}) => {
  const username = await newUser(page, 'session-focus');
  const others = await Promise.all(
    [1, 2, 3].map(async () => {
      const other = { request: await playwright.request.newContext({ baseURL }) };
      await signInAs(other, username);
      return other;
    })
  );
  // The clients have no name of their own: the list would call every one of them unknown.
  await page.route('**/api/me/sessions', async (route) => {
    const response = await route.fetch();
    const list = (await response.json()) as { id: string; device: string }[];
    await route.fulfill({ response, json: list.map((s) => ({ ...s, device: 'PC ' + s.id })) });
  });
  await page.goto('/settings/preferences');
  // This one stays in the list, without a button.
  const panel = page.getByRole('region', { name: 'Sessioni' });
  await removesInTurn(page, panel);
  await expect(panel.getByRole('listitem')).toHaveCount(1);
  await Promise.all(others.map((other) => other.request.dispose()));
});
