import type { Page } from '@playwright/test';
import { newUser, revocation } from './accounts';
import { checkA11y, expect, signIn, test, withinToastLife } from './fixtures';
import { removesInTurn } from './row-focus';

// Sessions and keys for the apps on the profile page, in Italian.
test.use({ locale: 'it-IT' });

test.beforeEach(async ({ page }) => {
  await signIn(page);
});

/** The status of a ping of the Subsonic API with `key`. */
async function ping(page: Page, key: string): Promise<string> {
  const answer = await page.request.get(`/rest/ping?f=json&v=1.16.1&c=e2e&apiKey=${key}`);
  return (await answer.json())['subsonic-response'].status;
}

test('a new key shows once with its copy button, then is revoked', async ({
  page,
  browserName
}) => {
  // The clipboard of the test: the browsers grant its permission differently.
  await page.addInitScript(() => {
    const clipboard = {
      writeText: async (text: string) =>
        void ((window as { copied?: string } & Window).copied = text)
    };
    Object.defineProperty(navigator, 'clipboard', { value: clipboard, configurable: true });
  });
  // A user of its own: the admin signs in for nearly every test, and with hundreds of sessions in the
  // list the two axe scans of /profile take 20 to 50 s in Firefox and WebKit.
  const username = await newUser(page, `keys-${browserName}`);
  const name = `Substreamer · ${browserName} ${Date.now()}`;
  await page.goto('/settings/preferences');
  const panel = page.getByRole('region', { name: 'Chiavi per le app' });
  await panel.getByLabel('Nome del dispositivo').fill(name);
  await panel.getByRole('button', { name: 'Crea chiave' }).click();

  const dialog = page.getByRole('dialog', { name: `Chiave per ${name}` });
  await expect(dialog).toBeVisible();
  const key = await dialog.getByLabel('Chiave').inputValue();
  expect(key).toMatch(/^[A-Za-z0-9]{24}$/);
  await dialog.getByRole('button', { name: 'Copia' }).click();
  await expect(dialog.getByRole('button', { name: 'Copiata' })).toBeVisible();
  expect(await page.evaluate(() => (window as { copied?: string } & Window).copied)).toBe(key);
  // How to connect: the address of the server, the username, the apps.
  await expect(dialog).toContainText(new URL(page.url()).origin);
  await expect(dialog).toContainText(username);
  for (const app of ['Substreamer', 'Symfonium', 'Feishin'])
    await expect(dialog).toContainText(app);
  await checkA11y(page);
  expect(await ping(page, key)).toBe('ok');

  await dialog.getByRole('button', { name: 'Fatto' }).click();
  await expect(dialog).toBeHidden();
  // The key shows nowhere once the dialog is closed.
  expect(await page.content()).not.toContain(key);
  const values = await page
    .locator('input')
    .evaluateAll((inputs) => inputs.map((i) => (i as HTMLInputElement).value));
  expect(values).not.toContain(key);

  const row = panel.getByRole('listitem').filter({ hasText: name });
  await expect(row).toContainText(`••••${key.slice(-4)}`);
  await expect(row).toContainText('Mai usata');
  await checkA11y(page);
  const confirm = await revocation(page, row.getByRole('button', { name: `Revoca ${name}` }), name);
  expect(await ping(page, key)).toBe('ok');
  await confirm.getByRole('button', { name: 'Revoca' }).click();
  await expect(confirm).toBeHidden();
  await expect(page.getByText(`Chiave revocata: ${name}.`)).toBeVisible();
  await expect(row).toHaveCount(0);
  expect(await ping(page, key)).toBe('failed');
});

test('after a key is revoked the focus goes to the next row', async ({ page, browserName }) => {
  await newUser(page, `keys-focus-${browserName}`);
  for (const name of ['Uno', 'Due', 'Tre']) {
    const made = await page.request.post('/api/me/app-keys', {
      data: { name },
      headers: { 'sec-fetch-site': 'same-origin' }
    });
    expect(made.status()).toBe(201);
  }
  await page.goto('/settings/preferences');
  await removesInTurn(page, page.getByRole('region', { name: 'Chiavi per le app' }), () =>
    page.getByRole('dialog').getByRole('button', { name: 'Revoca' }).press('Enter')
  );
});

test('the instructions for the apps show without a key', async ({ page }) => {
  await page.goto('/settings/preferences');
  const panel = page.getByRole('region', { name: 'Chiavi per le app' });
  for (const app of ['Substreamer', 'Symfonium', 'Feishin']) await expect(panel).toContainText(app);
  await expect(panel).toContainText(new URL(page.url()).origin);
});

test.describe('a failed end or revoke', () => {
  // The browser logs the answers that are not ok.
  test.use({ expectedErrors: [/status of (404|500)/] });

  test('tells why, and a session or key gone already leaves the list', async ({ page }) => {
    const now = Math.floor(Date.now() / 1000);
    const session = (id: string, device: string) => ({
      kind: 'session',
      auth_method: 'password',
      created_at: now,
      id,
      device,
      current: false,
      mobile: false,
      last_seen_at: now
    });
    let sessions = [session('b', 'Safari · iOS'), session('c', 'Chrome · Android')];
    await page.route('**/api/me/sessions', (route) => route.fulfill({ json: sessions }));
    await page.route('**/api/me/sessions/b', (route) => route.fulfill({ status: 500 }));
    await page.route('**/api/me/sessions/c', (route) => {
      sessions = sessions.filter((s) => s.id !== 'c');
      return route.fulfill({
        status: 404,
        json: { error: { code: 'not_found', message: 'gone' } }
      });
    });
    const key = { id: 3, name: 'Feishin · pc', hint: 'abcd', reenter: false, created_at: now };
    await page.route('**/api/me/app-keys', (route) => route.fulfill({ json: [key] }));
    await page.route('**/api/me/app-keys/3', (route) => route.fulfill({ status: 500 }));
    await page.goto('/settings/preferences');

    const rows = page.getByRole('region', { name: 'Sessioni' }).getByRole('listitem');
    const safari = rows.getByRole('button', { name: 'Disconnetti Safari · iOS' });
    await safari.press('Enter');
    await expect(page.getByText('Impossibile disconnettere Safari · iOS.')).toBeVisible();
    await expect(rows).toHaveCount(2);
    await expect(safari).toBeFocused();
    await rows.getByRole('button', { name: 'Disconnetti Chrome · Android' }).click();
    await expect(rows).toHaveCount(1);
    await expect(page.getByText('Impossibile disconnettere Chrome · Android.')).toHaveCount(
      0,
      withinToastLife
    );

    const keys = page.getByRole('region', { name: 'Chiavi per le app' });
    const feishin = keys.getByRole('button', { name: 'Revoca Feishin · pc' });
    await feishin.press('Enter');
    await page.getByRole('dialog').getByRole('button', { name: 'Revoca' }).press('Enter');
    await expect(page.getByRole('dialog')).toHaveCount(0);
    await expect(page.getByText('Impossibile revocare la chiave Feishin · pc.')).toBeVisible();
    await expect(keys.getByRole('listitem').filter({ hasText: 'Feishin · pc' })).toHaveCount(1);
    await expect(feishin).toBeFocused();
  });
});
