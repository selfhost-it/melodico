import { listener, saveQueue, signInAs } from './accounts';
import { checkA11y, expect, signIn, test } from './fixtures';

// The top bar and the user menu: everything from the keyboard.
// The albums of the edge library have no cover: the Tracks page gets 404 from GET /api/images/album/{id}.
test.use({ locale: 'it-IT', expectedErrors: [/status of 404/] });

test.beforeEach(async ({ page }) => {
  await signIn(page);
});

test('back and forward move through the history', async ({ page }) => {
  await page.goto('/albums');
  await page
    .getByRole('navigation', { name: 'Navigazione principale' })
    .getByRole('link', { name: 'Brani' })
    .click();
  await expect(page).toHaveURL(/\/tracks$/);
  await expect(page.getByRole('heading', { level: 1, name: 'Brani' })).toBeFocused();
  await page.getByRole('button', { name: 'Indietro' }).focus();
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/\/albums$/);
  // The navigation moves the focus to the title of the page; the forward button gets it back.
  await expect(page.getByRole('heading', { level: 1, name: 'Album' })).toBeFocused();
  await page.getByRole('button', { name: 'Avanti' }).focus();
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/\/tracks$/);
});

/** Opens the user menu from the keyboard and picks its item number `index` (0 is the first). */
async function pick(page: import('@playwright/test').Page, index: number) {
  await page
    .getByRole('navigation', { name: 'Navigazione principale' })
    .getByRole('button', { name: /Amministratore/ })
    .focus();
  await page.keyboard.press('Enter');
  const items = page.getByRole('menu').getByRole('menuitem');
  await expect(items.first()).toBeFocused();
  for (let i = 1; i <= index; i++) {
    await page.keyboard.press('ArrowDown');
    await expect(items.nth(i)).toBeFocused();
  }
  await page.keyboard.press('Enter');
}

test('the user menu lists its items and opens the users and the profile', async ({ page }) => {
  await page.goto('/');
  await page
    .getByRole('navigation', { name: 'Navigazione principale' })
    .getByRole('button', { name: /Amministratore/ })
    .focus();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('menu').getByRole('menuitem')).toHaveText([
    'Utenti su questo server',
    'Accedi con un altro utente',
    'Profilo e preferenze',
    'Esci'
  ]);
  await checkA11y(page);
  await page.keyboard.press('Escape');
  await pick(page, 0);
  await expect(page).toHaveURL(/\/users$/);
  await expect(page.getByRole('heading', { level: 1, name: 'Utenti' })).toBeFocused();
  await pick(page, 2);
  await expect(page).toHaveURL(/\/profile$/);
  await expect(page.getByRole('heading', { level: 1, name: 'Profilo e preferenze' })).toBeFocused();
});

test.describe('signing out', () => {
  // Without a session the app asks the server who is signed in, and gets a 401.
  test.use({ expectedErrors: [/status of 401/] });

  for (const [index, item] of [
    [1, 'Accedi con un altro utente'],
    [3, 'Esci']
  ] as const) {
    test(`"${item}" ends the session and opens the sign-in page`, async ({ page }) => {
      await page.goto('/');
      await pick(page, index);
      await expect(page).toHaveURL(/\/login$/);
      await expect(page.getByRole('heading', { level: 1, name: 'Accedi' })).toBeVisible();
      await page.goto('/albums');
      await expect(page).toHaveURL(/\/login\?next=%2Falbums$/);
    });
  }
});

test('"Esci" while a track plays: the server hears it stop, and nothing gets a 401', async ({
  page,
  playwright,
  baseURL,
  browserName
}) => {
  const ids = await listener(page, `esce-${browserName}`, browserName);
  const me = await page.request.get('/api/auth/me');
  const { username, display_name } = (await me.json()) as {
    username: string;
    display_name: string;
  };
  await saveQueue(page, ids);
  await page.goto('/albums');
  const top = page.getByRole('banner');
  await top.getByRole('button', { name: 'Riproduci', exact: true }).click();
  await expect(top.getByRole('button', { name: 'Pausa', exact: true })).toBeVisible();
  // The next track: a change of the queue, saved 2 s later, unless the sign-out saves it first.
  await page.keyboard.press('Shift+ArrowRight');
  const refused: string[] = [];
  page.on('response', (answer) => {
    if (answer.status() === 401) refused.push(`${answer.request().method()} ${answer.url()}`);
  });
  await page
    .getByRole('navigation', { name: 'Navigazione principale' })
    .getByRole('button', { name: new RegExp(display_name) })
    .click();
  await page.getByRole('menuitem', { name: 'Esci' }).click();
  await expect(page.getByRole('heading', { level: 1, name: 'Accedi' })).toBeVisible();
  // What another device sees: the user no longer listens to anything.
  const admin = { request: await playwright.request.newContext({ baseURL }) };
  await signIn(admin);
  const answer = await admin.request.get('/api/admin/users');
  const { users } = (await answer.json()) as {
    users: { username: string; now_playing: unknown[] }[];
  };
  expect(users.find((user) => user.username === username)?.now_playing).toEqual([]);
  await admin.request.post('/api/auth/logout', { headers: { 'sec-fetch-site': 'same-origin' } });
  await admin.request.dispose();
  expect(refused).toEqual([]);
  // The queue as it was at the sign-out: past the first track.
  const again = { request: await playwright.request.newContext({ baseURL }) };
  await signInAs(again, username);
  const queue = (await (await again.request.get('/api/me/queue')).json()) as {
    current_index: number;
  };
  expect(queue.current_index).toBeGreaterThan(0);
  await again.request.post('/api/auth/logout', { headers: { 'sec-fetch-site': 'same-origin' } });
  await again.request.dispose();
});
