import type { Page } from '@playwright/test';
import { listener, newUser, saveQueue, userWith } from './accounts';
import { checkA11y, expect, signIn, test } from './fixtures';

import { trackId } from './library';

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
  await page.goto('/settings/preferences');
  await expect(page.getByRole('heading', { level: 1, name: 'Impostazioni' })).toBeVisible();
  await checkA11y(page);

  const teal = page
    .getByRole('radiogroup', { name: 'Colore d’accento' })
    .getByRole('radio', { name: 'Turchese' });
  await teal.click();
  await expect(teal).toBeChecked();
  await expect(page.locator('html')).toHaveAttribute('data-accent', 'teal');
  await expect.poll(() => accentColor(page)).toBe('#2fd3c6');

  await page
    .getByRole('radiogroup', { name: 'Lingua' })
    .getByRole('radio', { name: 'English' })
    .click();
  await expect(page.getByRole('heading', { level: 1, name: 'Settings' })).toBeVisible();
  await expect(page.locator('html')).toHaveAttribute('lang', 'en');
  await expect(page).toHaveTitle('Settings – melodico');
  await expect.poll(saved).toMatchObject({ accent: '#2FD3C6', language: 'en' });

  await page.reload();
  await expect(page.getByRole('heading', { level: 1, name: 'Settings' })).toBeVisible();
  await expect(page.locator('html')).toHaveAttribute('data-accent', 'teal');
  await expect.poll(() => accentColor(page)).toBe('#2fd3c6');
  await expect(
    page.getByRole('radiogroup', { name: 'Accent color' }).getByRole('radio', { name: 'Teal' })
  ).toBeChecked();
  await checkA11y(page);
});

test('the covers, the album view and the ambient background are saved', async ({ page }) => {
  const saved = await ownPrefs(page);
  await page.goto('/settings/preferences');
  await page
    .getByRole('radiogroup', { name: 'Copertine' })
    .getByRole('radio', { name: 'Grandi' })
    .click();
  await page
    .getByRole('radiogroup', { name: 'Vista predefinita degli album' })
    .getByRole('radio', { name: 'Elenco' })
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
  await page.goto('/settings/preferences');
  const account = page.getByRole('region', { name: 'Account' });
  await expect(account.getByText('e2e', { exact: true })).toBeVisible();
  await expect(account).toContainText(/Amministratore · dal [0-9]+ [a-z]+ [0-9]{4}/);
  await expect(account).toContainText('Password di melodico');
  const name = page.getByLabel('Nome visualizzato');
  await name.fill('Edo E2E');
  await page.getByRole('button', { name: 'Salva' }).click();
  await expect(page.getByText('Nome salvato.')).toBeVisible();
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
    await page.goto('/settings/preferences');
    await page.getByLabel('Password attuale').fill('la-password-attuale');
    await page.getByLabel('Nuova password').fill('troppo-debole');
    await page.getByRole('button', { name: 'Cambia password' }).click();
    await expect(page.getByLabel('Nuova password')).toHaveAttribute('aria-invalid', 'true');
    await page.getByLabel('Nuova password').fill('una-password-lunga-e-nuova');
    await expect(
      page.getByRole('checkbox', { name: 'Esci dagli altri dispositivi' })
    ).toBeChecked();
    await page.getByRole('button', { name: 'Cambia password' }).click();
    await expect(
      page.getByText('Password cambiata. Gli altri dispositivi sono stati disconnessi.')
    ).toBeVisible();
    expect(body).toEqual({
      current: 'la-password-attuale',
      new: 'una-password-lunga-e-nuova',
      revoke_others: true
    });
    await expect(page.getByLabel('Nuova password')).toHaveValue('');
  });

  test('the new password shows on request, and hides again once saved', async ({ page }) => {
    // A user of its own: the sessions of the admin, hundreds by now, slow down axe (keys.spec.ts).
    await newUser(page, 'password');
    let sent = 0;
    await page.route('**/api/me/password', (route) => {
      sent++;
      return route.fulfill({ json: { revoked: 0 } });
    });
    await page.goto('/settings/preferences');
    const account = page.getByRole('region', { name: 'Account' });
    const field = account.getByLabel('Nuova password');
    const save = account.getByRole('button', { name: 'Cambia password' });
    await account.getByLabel('Password attuale').fill('la-password-attuale');
    await expect(field).toHaveAttribute('type', 'password');
    // Only the new password has the button.
    await account.getByRole('button', { name: 'Mostra la password' }).click();
    await expect(field).toHaveAttribute('type', 'text');
    await expect(account.getByLabel('Password attuale')).toHaveAttribute('type', 'password');

    // The browser still asks for the password and its length.
    await save.click();
    await expect(field).toBeFocused();
    await field.pressSequentially('corta');
    await save.click();
    const short = (input: HTMLInputElement) => input.validity.tooShort;
    expect(await field.evaluate(short)).toBe(true);
    expect(sent).toBe(0);
    await checkA11y(page);

    await field.fill('una-password-lunga-e-nuova');
    await save.click();
    await expect(page.getByText(/^Password cambiata\./)).toBeVisible();
    expect(sent).toBe(1);
    await expect(field).toHaveValue('');
    await expect(field).toHaveAttribute('type', 'password');
    await expect(account.getByRole('button', { name: 'Mostra la password' })).toBeVisible();
  });
});

test('the next music stream uses the chosen quality within the account limit', async ({
  page,
  request,
  browserName
}) => {
  const [id] = await listener(page, 'quality', browserName);
  const me = await (await page.request.get('/api/auth/me')).json();
  await signIn({ request });
  const changed = await request.patch('/api/admin/users/' + me.id, {
    headers: { 'sec-fetch-site': 'same-origin' },
    data: { max_quality: '320' }
  });
  expect(changed.status()).toBe(204);
  await saveQueue(page, [id]);
  await page.goto('/settings/preferences');
  const quality = page.getByRole('radiogroup', { name: 'Qualità dello streaming' });
  await expect(quality.getByRole('radio', { name: 'Originale' })).toBeDisabled();
  await expect(quality.getByRole('radio', { name: '320 kbps' })).toBeChecked();
  const low = quality.getByRole('radio', { name: '128 kbps' });
  await low.check();
  await expect
    .poll(async () => (await page.request.get('/api/me/prefs')).json())
    .toMatchObject({ stream_quality: '128' });
  await page.reload();
  await expect(low).toBeChecked();
  await checkA11y(page);
  const stream = page.waitForRequest(
    (r) => r.method() === 'GET' && r.url().includes(`/tracks/${id}/stream?`)
  );
  await page.getByRole('banner').getByRole('button', { name: 'Riproduci', exact: true }).click();
  expect(new URL((await stream).url()).searchParams.get('quality')).toBe('128');
});

test('history can be frozen, cancelled with Escape, then cleared on a phone', async ({ page }) => {
  await newUser(page, 'history');
  const id = await trackId(page, 'Lungo');
  const saved = await page.request.post('/api/plays', {
    headers: { 'sec-fetch-site': 'same-origin' },
    data: { track_id: id, played_at: Math.floor(Date.now() / 1000) - 120, listened_ms: 30_000 }
  });
  expect(saved.status()).toBe(204);
  const home = async () => (await page.request.get('/api/me/home?tz=UTC')).json();
  expect((await home()).rhythm.peak).toBeTruthy();
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto('/settings/preferences');
  const stats = page.getByRole('switch', { name: 'Statistiche di ascolto nella Home' });
  await stats.click();
  await expect
    .poll(async () => (await page.request.get('/api/me/prefs')).json())
    .toMatchObject({ listening_stats: false });
  await page.reload();
  await expect(stats).toHaveAttribute('aria-checked', 'false');
  const clear = page.getByRole('button', { name: 'Cancella la cronologia…' });
  await clear.click();
  const dialog = page.getByRole('alertdialog', { name: 'Cancellare tutti i tuoi ascolti?' });
  await expect(dialog.getByRole('button', { name: 'Annulla' })).toBeFocused();
  await checkA11y(page);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
  await page.keyboard.press('Escape');
  await expect(clear).toBeFocused();
  expect((await home()).rhythm.peak).toBeTruthy();
  await clear.click();
  await dialog.getByRole('button', { name: 'Cancella' }).click();
  await expect(page.getByText('Cronologia cancellata.')).toBeVisible();
  await expect(clear).toBeFocused();
  expect(await home()).toMatchObject({ rhythm: { peak: null }, week: { listened_ms: 0 } });
});

test.describe('when clearing history fails', () => {
  test.use({ expectedErrors: [/status of (403|500)/] });

  for (const [status, code, message] of [
    [500, 'internal', 'Impossibile cancellare la cronologia.'],
    [403, 'forbidden_permission', 'Non hai il permesso per farlo.']
  ] as const) {
    test(`a ${status} shows one error and Escape still works`, async ({ page }) => {
      await newUser(page, 'history-error');
      await page.route('**/api/me/plays', (route) =>
        route.fulfill({ status, json: { error: { code, message: 'failed' } } })
      );
      await page.goto('/settings/preferences');
      const clear = page.getByRole('button', { name: 'Cancella la cronologia…' });
      await clear.click();
      const dialog = page.getByRole('alertdialog');
      await dialog.getByRole('button', { name: 'Cancella' }).click();
      await expect(dialog.getByRole('button', { name: 'Annulla' })).toBeFocused();
      const toasts = page.getByRole('status').filter({ hasText: message });
      await expect(toasts.locator('p')).toHaveText([message]);
      await checkA11y(page);
      await page.keyboard.press('Escape');
      await expect(dialog).toBeHidden();
      await expect(clear).toBeFocused();
    });
  }
});

test('Authentik manages an account without a local password', async ({ page }) => {
  await page.route('**/api/auth/me', async (route) => {
    const me = await (await route.fetch()).json();
    await route.fulfill({
      json: { ...me, oidc: true, local_password: false, email: 'marta@example.org' }
    });
  });
  await page.goto('/settings/preferences');
  const account = page.getByRole('region', { name: 'Account' });
  await expect(account).toContainText('marta@example.org');
  await expect(account.getByLabel('Nome visualizzato')).toBeDisabled();
  await expect(account).toContainText('Questo account è gestito da Authentik');
  await expect(account.getByLabel('Nuova password')).toHaveCount(0);
});

test('audiobook preferences persist on a phone', async ({ page }) => {
  await newUser(page, 'book-prefs');
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto('/settings/preferences');
  const card = page.getByRole('region', { name: 'Audiolibri', exact: true });
  const option = (group: string, name: string) =>
    card.getByRole('radiogroup', { name: group }).getByRole('radio', { name, exact: true });
  const speed = option('Velocità predefinita', '1,2×');
  const back = option('Salta indietro', '30 s');
  const forward = option('Salta avanti', '60 s');
  const finish = card.getByRole('switch', { name: 'Segna come finito da solo' });
  await expect(finish).toBeChecked();
  await speed.check();
  await back.check();
  await forward.check();
  await finish.click();
  await expect
    .poll(async () => (await page.request.get('/api/me/prefs')).json())
    .toMatchObject({
      book_speed: 1.2,
      book_skip_back: 30,
      book_skip_forward: 60,
      book_auto_finish: false
    });
  await page.reload();
  for (const control of [speed, back, forward]) await expect(control).toBeChecked();
  await expect(finish).not.toBeChecked();
  await card.scrollIntoViewIfNeeded();
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
  await checkA11y(page);
});

test('a music-only account has no audiobook settings', async ({ page, playwright, baseURL }) => {
  await userWith(page, await playwright.request.newContext({ baseURL }), 'music-prefs', {
    music: true,
    audiobooks: false,
    radio: false
  });
  await page.goto('/settings/preferences');
  await expect(page.getByRole('radiogroup', { name: 'Qualità dello streaming' })).toBeVisible();
  await expect(page.getByRole('region', { name: 'Audiolibri', exact: true })).toHaveCount(0);
  await checkA11y(page);
});
