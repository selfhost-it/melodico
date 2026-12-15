import type { Page } from '@playwright/test';
import { checkA11y, expect, serverInfo, signIn, test } from './fixtures';
import { user } from './user';

// The sign-in page.
test.use({ locale: 'it-IT' });

async function fill(page: Page, username: string, password: string): Promise<void> {
  await page.getByLabel('Nome utente').fill(username);
  await page.getByLabel('Password', { exact: true }).fill(password);
  await page.getByRole('button', { name: 'Accedi', exact: true }).click();
}

test('signs in and comes back to the page asked for', async ({ page }) => {
  await page.goto('/login?next=%2Fartists');
  await expect(page.getByRole('heading', { level: 1, name: 'Accedi' })).toBeVisible();
  await expect(page).toHaveTitle('Accedi – melodico');
  await expect(page.getByText(/^melodico \d+\.\d+\.\d+(-[\w.]+)?$/)).toBeVisible();
  // The wall shows logo B in the accent instead of the 120 px name of the sign-in page.
  const logo = page.locator('.wall svg');
  await expect(logo).toHaveCSS('color', 'rgb(198, 244, 50)');
  expect((await logo.boundingBox())?.height).toBeGreaterThan(32);
  await expect(
    page.getByText('Password dimenticata? Chiedi all’amministratore del server.')
  ).toBeVisible();
  await expect(
    page.getByRole('checkbox', { name: 'Ricordami su questo dispositivo' })
  ).toBeChecked();
  await checkA11y(page);
  await fill(page, user.username, user.password);
  await expect(page).toHaveURL(/\/artists$/);
  await expect(page.getByRole('heading', { level: 1, name: 'Artisti' })).toBeVisible();
});

test('asks for the missing fields, and shows the password on demand', async ({ page }) => {
  await page.goto('/login');
  await page.getByRole('button', { name: 'Accedi', exact: true }).click();
  await expect(page.getByText('Scrivi il nome utente.')).toBeVisible();
  await expect(page.getByText('Scrivi la password.')).toBeVisible();
  await expect(page.getByLabel('Nome utente')).toHaveAttribute('aria-invalid', 'true');
  await checkA11y(page);
  const password = page.getByLabel('Password', { exact: true });
  await password.fill('segreta');
  await page.getByRole('button', { name: 'Mostra la password' }).click();
  await expect(password).toHaveAttribute('type', 'text');
  await expect(page.getByRole('button', { name: 'Nascondi la password' })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
});

test.describe('failures', () => {
  // The browser reports the answers that are not ok, and the requests that never get one.
  test.use({ expectedErrors: [/status of 4\d\d|Failed to load|ERR_|NS_ERROR|failed|Failed/] });

  test('wrong credentials', async ({ page }, info) => {
    await page.goto('/login');
    // A user that does not exist: the failures of the test admin would slow its sign-in down.
    await fill(page, `nessuno-${info.project.name}`, 'sbagliata-davvero');
    await expect(page.getByRole('alert')).toHaveText('Nome utente o password non corretti.');
    await expect(page.getByLabel('Password', { exact: true })).toHaveValue('');
    await expect(page.getByLabel('Password', { exact: true })).toHaveAttribute(
      'aria-invalid',
      'true'
    );
    await checkA11y(page);
  });

  test('too many attempts: the wait counts down', async ({ page }) => {
    await page.clock.install();
    await page.route('**/api/auth/login', (route) =>
      route.fulfill({
        status: 429,
        headers: { 'retry-after': '30' },
        json: { error: { code: 'too_many_attempts', message: 'too many attempts' } }
      })
    );
    await page.goto('/login');
    await fill(page, user.username, 'sbagliata-davvero');
    await expect(page.getByRole('alert')).toHaveText(
      'Troppi tentativi. Per sicurezza, riprova tra 30 secondi.'
    );
    // The clock of the page flows meanwhile: a slow browser may already show 29.
    const wait = page.getByRole('button', { name: /^Attendi \d+ secondi$/ });
    await expect(wait).toHaveAttribute('aria-disabled', 'true');
    await checkA11y(page);
    const before = Number((await wait.textContent())?.match(/\d+/)?.[0]);
    expect(before).toBeGreaterThan(20);
    await page.clock.runFor(5_000);
    await expect
      .poll(async () => Number((await wait.textContent())?.match(/\d+/)?.[0]))
      .toBeLessThanOrEqual(before - 5);
    await page.clock.runFor(30_000);
    await expect(page.getByRole('button', { name: 'Accedi', exact: true })).toHaveAttribute(
      'aria-disabled',
      'false'
    );
  });

  test('a long wait is told in minutes and stays after a reload', async ({ page }) => {
    await page.route('**/api/auth/login', (route) =>
      route.fulfill({
        status: 429,
        headers: { 'retry-after': '883' },
        json: { error: { code: 'too_many_attempts', message: 'too many attempts' } }
      })
    );
    await page.goto('/login');
    await fill(page, user.username, 'sbagliata-davvero');
    const told = 'Troppi tentativi. Per sicurezza, riprova tra circa 15 minuti.';
    await expect(page.getByRole('alert')).toHaveText(told);
    const wait = page.getByRole('button', { name: 'Attendi circa 15 minuti' });
    await expect(wait).toHaveAttribute('aria-disabled', 'true');
    await page.reload();
    await expect(page.getByRole('alert')).toHaveText(told);
    await expect(wait).toHaveAttribute('aria-disabled', 'true');
    await checkA11y(page);
  });

  test('a server that does not answer', async ({ page }) => {
    await page.goto('/login');
    await page.route('**/api/auth/login', (route) => route.abort());
    await fill(page, user.username, user.password);
    await expect(page.getByRole('alert')).toHaveText(
      'Server non raggiungibile. Controlla la connessione e riprova.'
    );
    await checkA11y(page);
  });

  test('Authentik finds no account for the email', async ({ page }) => {
    await page.goto('/login?oidc_error=oidc_no_account');
    await expect(page.getByRole('alert')).toHaveText(
      'Non c’è un account per questa email: chiedi all’amministratore.'
    );
    await checkA11y(page);
  });

  test('the identity provider refuses', async ({ page }) => {
    await page.goto('/login?oidc_error=oidc_denied');
    await expect(page.getByRole('alert')).toHaveText(
      'Il provider d’identità non ti ha dato accesso a melodico.'
    );
    await checkA11y(page);
  });
});

test('signs in with the identity provider (a fake one)', async ({ page }) => {
  await serverInfo(page, { oidc: { display_name: 'Authentik' } });
  // The fake provider stands at the start of the flow and sends the browser to the callback, which
  // would open the session and go home. Each page moves on by script: WebKit can fulfill neither a
  // redirect nor, here, show a page to click.
  const go = (to: string) =>
    `<!doctype html><title>IdP</title><script>location.replace('${to}')</script>`;
  let asked = { remember: '', next: '' };
  let callback = false;
  await page.route(
    (url) => url.pathname === '/api/auth/oidc/start',
    (route) => {
      asked = Object.fromEntries(new URL(route.request().url()).searchParams) as typeof asked;
      return route.fulfill({
        contentType: 'text/html',
        body: go('/api/auth/oidc/callback?code=c&state=s')
      });
    }
  );
  await page.route(
    (url) => url.pathname === '/api/auth/oidc/callback',
    (route) => {
      callback = true;
      return route.fulfill({ contentType: 'text/html', body: go(asked.next) });
    }
  );
  await page.goto('/login?next=%2Fartists');
  await expect(page.getByText('oppure', { exact: true })).toBeVisible();
  await checkA11y(page);
  await page.getByRole('checkbox', { name: 'Ricordami su questo dispositivo' }).uncheck();
  // The session the callback would open: that of the test admin.
  await signIn(page);
  await page.getByRole('button', { name: 'Accedi con Authentik' }).click();
  await expect(page).toHaveURL(/\/artists$/);
  await expect(page.getByRole('heading', { level: 1, name: 'Artisti' })).toBeVisible();
  expect([asked, callback]).toEqual([{ remember: 'false', next: '/artists' }, true]);
});

test('without an identity provider there is no second way in', async ({ page }) => {
  await page.goto('/login');
  await expect(page.getByRole('heading', { level: 1, name: 'Accedi' })).toBeVisible();
  await expect(page.getByText('oppure', { exact: true })).toHaveCount(0);
});

test('a server without its first admin opens the setup', async ({ page }) => {
  await serverInfo(page, { needs_setup: true });
  await page.goto('/login');
  await expect(page).toHaveURL(/\/setup$/);
});

test.describe('the logo', () => {
  test.use({ viewport: { width: 1440, height: 900 } });

  test('lines up with the address below it on the wall', async ({ page }) => {
    await page.goto('/login');
    // The path of the "m" starts 5.7 px right of its ink at this size: the round end of its stroke.
    const wave = (await page.locator('.wall svg g').boundingBox())!;
    const host = (await page.locator('.wall .host').boundingBox())!;
    expect(Math.abs(wave.x - host.x)).toBeLessThan(8);
  });
});

test.describe('on a phone', () => {
  // The made-up link of a new password answers 404 (links.spec.ts).
  test.use({
    viewport: { width: 390, height: 844 },
    expectedErrors: [/status of 404/]
  });

  for (const path of ['/login', '/reset-password/nessuno']) {
    test(`${path} shows the logo above the form`, async ({ page }) => {
      await page.goto(path);
      await expect(page.locator('.wall')).toBeHidden();
      const logo = page.locator('main svg.mark');
      await expect(logo).toBeVisible();
      expect((await logo.boundingBox())!.height).toBeGreaterThanOrEqual(32);
      await checkA11y(page);
    });
  }
});
