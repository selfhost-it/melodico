import type { APIRequestContext, Page } from '@playwright/test';
import { checkA11y, expect, homeHeading, madeUsers, test } from './fixtures';
import { user } from './user';

// The links to a new password, made by the admin of the test server through the API.
test.use({ locale: 'it-IT' });
// The browser reports the answers of the links that do not work.
test.use({ expectedErrors: [/status of 4\d\d/] });

const origin = { 'sec-fetch-site': 'same-origin' };

/** The API as the admin of the test server, in a cookie jar of its own. */
async function asAdmin(request: APIRequestContext): Promise<APIRequestContext> {
  const answer = await request.post('/api/auth/login', {
    data: { username: user.username, password: user.password },
    headers: origin
  });
  expect(answer.status()).toBe(200);
  return request;
}

/** A name nobody has: the browsers run the tests side by side on the same server. */
const someone = (page: Page, what: string) =>
  `${what}-${page.context().browser()?.browserType().name()}-${Date.now()}`;

async function choose(page: Page, password: string, confirm = password): Promise<void> {
  await page.getByLabel('Password', { exact: true }).fill(password);
  await page.getByLabel('Conferma la password').fill(confirm);
}

test('a new password, then the sign-in with it', async ({ page, request }) => {
  const admin = await asAdmin(request);
  // A user of its own, created by the admin.
  const username = someone(page, 'reset');
  const created = await admin.post('/api/admin/users', {
    data: { username, password: 'la-password-vecchia', role: 'user' },
    headers: origin
  });
  expect(created.status()).toBe(201);
  madeUsers.push(username);
  const { id } = await created.json();
  const reset = await admin.post(`/api/admin/users/${id}/password-reset`, { headers: origin });
  expect(reset.status()).toBe(201);
  const { link } = await reset.json();

  await page.goto(link);
  await expect(page.getByRole('heading', { level: 1, name: 'Nuova password' })).toBeVisible();
  await expect(page.getByText(`Scegli una nuova password per ${username}.`)).toBeVisible();
  // The rules show before any attempt, as in Profile, "Change password".
  await expect(page.getByLabel('Password', { exact: true })).toHaveAccessibleDescription(
    'Almeno 10 caratteri, diversa dal nome utente.'
  );
  await checkA11y(page);
  await choose(page, 'la-password-nuova');
  await page.getByRole('button', { name: 'Salva la password' }).click();
  await expect(page.getByText('Password cambiata. Accedi con la nuova password.')).toBeVisible();
  await checkA11y(page);
  await page.getByRole('link', { name: 'Vai all’accesso' }).click();
  await page.getByLabel('Nome utente').fill(username);
  await page.getByLabel('Password', { exact: true }).fill('la-password-nuova');
  await page.getByRole('button', { name: 'Accedi', exact: true }).click();
  await expect(page.getByRole('heading', { level: 1, name: homeHeading })).toBeVisible();
  await page.goto(link);
  await expect(page.getByRole('alert')).toHaveText('Questo link è già stato usato.');
});

test('an expired link for a new password', async ({ page }) => {
  await page.route('**/api/password-reset/scaduto', (route) =>
    route.fulfill({ status: 410, json: { error: { code: 'link_expired', message: 'expired' } } })
  );
  await page.goto('/reset-password/scaduto');
  await expect(page.getByRole('alert')).toHaveText(
    'Questo link è scaduto. Chiedi all’amministratore un nuovo link.'
  );
  await checkA11y(page);
});

test('a link that never existed', async ({ page }) => {
  await page.goto('/reset-password/mai-esistito');
  await expect(page.getByRole('alert')).toContainText('Questo link non esiste');
  await checkA11y(page);
  await page.getByRole('link', { name: 'Vai all’accesso' }).click();
  await expect(page.getByRole('heading', { level: 1, name: 'Accedi' })).toBeVisible();
});
