import type { Page } from '@playwright/test';
import { newUser } from './accounts';
import { checkA11y, expect, signIn, test } from './fixtures';

// The profile page: preferences and account, in Italian.
test.use({ locale: 'it-IT' });

test.beforeEach(async ({ page }) => {
  await signIn(page);
});

/** Keeps the preferences of this test only, since the other tests share the user; returns the last saved. */
async function ownPrefs(page: Page): Promise<() => Record<string, unknown> | undefined> {
  let saved: Record<string, unknown> | undefined;
  await page.route('**/api/me/prefs', async (route) => {
    if (route.request().method() === 'PUT') {
      saved = route.request().postDataJSON();
      return route.fulfill({ json: saved });
    }
    const answer = await route.fetch();
    return route.fulfill({ response: answer, json: saved ?? (await answer.json()) });
  });
  return () => saved;
}

const accentColor = (page: Page) =>
  page.evaluate(() =>
    getComputedStyle(document.documentElement).getPropertyValue('--accent').trim()
  );

test('the accent and the language change at once and stay after a reload', async ({
  page,
  browserName
}) => {
  // A user of its own: the sessions of the admin, hundreds by now, slow down axe (keys.spec.ts).
  await newUser(page, `profile-${browserName}`);
  const saved = await ownPrefs(page);
  await page.goto('/profile');
  await expect(page.getByRole('heading', { level: 1, name: 'Profilo e preferenze' })).toBeVisible();
  await checkA11y(page);

  const teal = page
    .getByRole('group', { name: 'Colore d’accento' })
    .getByRole('button', { name: 'Turchese' });
  await teal.click();
  await expect(teal).toHaveAttribute('aria-pressed', 'true');
  await expect(page.locator('html')).toHaveAttribute('data-accent', 'teal');
  await expect.poll(() => accentColor(page)).toBe('#2fd3c6');

  await page
    .getByRole('group', { name: 'Lingua' })
    .getByRole('button', { name: 'English' })
    .click();
  await expect(
    page.getByRole('heading', { level: 1, name: 'Profile and preferences' })
  ).toBeVisible();
  await expect(page.locator('html')).toHaveAttribute('lang', 'en');
  await expect(page).toHaveTitle('Profile and preferences – melodico');
  await expect.poll(saved).toMatchObject({ accent: '#2FD3C6', language: 'en' });

  await page.reload();
  await expect(
    page.getByRole('heading', { level: 1, name: 'Profile and preferences' })
  ).toBeVisible();
  await expect(page.locator('html')).toHaveAttribute('data-accent', 'teal');
  await expect.poll(() => accentColor(page)).toBe('#2fd3c6');
  await expect(
    page.getByRole('group', { name: 'Accent color' }).getByRole('button', { name: 'Teal' })
  ).toHaveAttribute('aria-pressed', 'true');
  await checkA11y(page);
});

test('the covers, the album view and the ambient background are saved', async ({ page }) => {
  const saved = await ownPrefs(page);
  await page.goto('/profile');
  await page
    .getByRole('group', { name: 'Copertine' })
    .getByRole('button', { name: 'Grandi' })
    .click();
  await page
    .getByRole('group', { name: 'Vista predefinita degli album' })
    .getByRole('button', { name: 'Elenco' })
    .click();
  const ambient = page.getByRole('switch', { name: 'Sfondo dal colore della copertina' });
  const before = (await ambient.getAttribute('aria-checked')) === 'true';
  await ambient.click();
  await expect
    .poll(saved)
    .toMatchObject({ cover_size: 'large', album_view: 'list', ambient: !before, language: 'auto' });
});

test('the display name changes in the sidebar too', async ({ page }) => {
  await page.route('**/api/me/profile', async (route) => {
    const me = await (await page.request.get('/api/auth/me')).json();
    return route.fulfill({ json: { ...me, ...route.request().postDataJSON() } });
  });
  await page.goto('/profile');
  const account = page.getByRole('region', { name: 'Account' });
  await expect(account.getByText('e2e', { exact: true })).toBeVisible();
  const name = page.getByLabel('Nome visualizzato');
  await name.fill('Edo E2E');
  await page.getByRole('button', { name: 'Salva' }).click();
  await expect(page.getByText('Profilo salvato.')).toBeVisible();
  await expect(page.getByRole('navigation', { name: 'Navigazione principale' })).toContainText(
    'Edo E2E'
  );
});

test.describe('the password', () => {
  // The browser logs the 422 of the weak password.
  test.use({ expectedErrors: [/status of 422/] });

  test('a weak new password tells the rules, a good one is changed', async ({ page }) => {
    let body: Record<string, unknown> | undefined;
    await page.route('**/api/me/password', async (route) => {
      body = route.request().postDataJSON();
      if (body?.new === 'troppo-debole')
        return route.fulfill({
          status: 422,
          json: { error: { code: 'weak_password', message: 'weak' } }
        });
      return route.fulfill({ json: { revoked: 2 } });
    });
    await page.goto('/profile');
    await page.getByLabel('Password attuale').fill('la-password-attuale');
    await page.getByLabel('Nuova password').fill('troppo-debole');
    await page.getByRole('button', { name: 'Cambia password' }).click();
    await expect(page.getByLabel('Nuova password')).toHaveAttribute('aria-invalid', 'true');
    await page.getByLabel('Nuova password').fill('una-password-lunga-e-nuova');
    await page.getByRole('switch', { name: 'Esci dagli altri dispositivi' }).click();
    await page.getByRole('button', { name: 'Cambia password' }).click();
    await expect(page.getByText('Password cambiata.')).toBeVisible();
    expect(body).toEqual({
      current: 'la-password-attuale',
      new: 'una-password-lunga-e-nuova',
      revoke_others: true
    });
    await expect(page.getByLabel('Nuova password')).toHaveValue('');
  });
});
