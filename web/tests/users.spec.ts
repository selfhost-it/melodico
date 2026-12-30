import type { Page } from '@playwright/test';
import { newUser, signInAs } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { trackId } from './library';
import { openCard } from './users';

// The Users page of the admins, in Italian. Each test has users
// of its own: the browsers run side by side on the same server.
test.use({ locale: 'it-IT' });

const origin = { 'sec-fetch-site': 'same-origin' };

/** The user `name` as GET /api/admin/users gives it. */
async function adminView(page: Page, name: string) {
  const answer = await page.request.get('/api/admin/users');
  const { users } = (await answer.json()) as {
    users: {
      username: string;
      email: string | null;
      role: string;
      permissions: string[];
      max_quality: string;
    }[];
  };
  return users.find((user) => user.username === name);
}

test('the rights of a user change from the keyboard, then "Salva"', async ({
  page,
  browserName
}) => {
  const name = await newUser(page, `diritti-${browserName}`);
  await openCard(page, name);
  await checkA11y(page);
  await expect(page.getByText('Ascolta, vota, crea playlist e preferiti.')).toBeVisible();

  const detail = page.getByRole('region', { name, exact: true });
  await expect(detail.getByRole('switch', { name: 'Modificare i metadati' })).toHaveCount(0);
  const quality = detail.getByRole('region', { name: 'Qualità massima in streaming' });
  const status = detail.getByRole('status');
  await expect(status).toHaveText('');
  const initial = await status.evaluateHandle((node) => node);

  // The arrows move between the roles; the switches toggle with the space bar.
  await page.getByRole('radio', { name: /^Utente/ }).focus();
  await page.keyboard.press('ArrowDown');
  await expect(page.getByRole('radio', { name: /^Solo ascolto/ })).toBeChecked();
  // What the AI does in this version: the covers of the playlists.
  await expect(
    page.getByText('Copertine delle playlist generate da un provider AI.')
  ).toBeVisible();
  await page.getByRole('switch', { name: 'Usare le funzioni AI' }).focus();
  await page.keyboard.press('Space');
  await page.getByRole('switch', { name: 'Radio', exact: true }).click();
  await quality.getByRole('button', { name: '128 kbps' }).click();

  await expect(status).toHaveText(`Modifiche non salvate per ${name}`);
  expect(await status.evaluate((node, before) => node === before, initial)).toBe(true);
  expect(await adminView(page, name)).toMatchObject({ role: 'user', max_quality: 'original' });
  await checkA11y(page);
  await detail.getByRole('button', { name: 'Salva', exact: true }).press('Enter');
  await expect(page.getByText(`Modifiche salvate per ${name}.`)).toBeVisible();
  await expect(status).toHaveText('');
  await expect(quality).toBeFocused();
  expect(await adminView(page, name)).toMatchObject({
    role: 'listener',
    permissions: ['app_access', 'use_ai'],
    libraries: { radio: false },
    max_quality: '128'
  });

  // "Annulla" drops a draft.
  await page.getByRole('switch', { name: 'Accesso dalle app' }).click();
  await detail.getByRole('button', { name: 'Annulla', exact: true }).press('Enter');
  await expect(status).toHaveText('');
  await expect(detail.getByRole('heading', { name: 'Permessi' })).toBeFocused();
  await expect(page.getByRole('switch', { name: 'Accesso dalle app' })).toBeChecked();
});

test('on a phone, save and cancel keep focus on the permissions below the pinned title', async ({
  page,
  browserName
}) => {
  await page.setViewportSize({ width: 390, height: 844 });
  const name = await newUser(page, `focus-${browserName}`);
  await openCard(page, name);
  const detail = page.getByRole('region', { name, exact: true });
  const heading = detail.getByRole('heading', { name: 'Permessi' });
  const permission = detail.getByRole('switch', { name: 'Usare le funzioni AI' });
  for (const action of ['Salva', 'Annulla']) {
    await permission.click();
    await detail.getByRole('button', { name: action, exact: true }).press('Enter');
    await expect(heading).toBeFocused();
    await expect(heading).toBeInViewport({ ratio: 1 });
    const title = await page.getByRole('heading', { level: 1 }).boundingBox();
    expect((await heading.boundingBox())!.y).toBeGreaterThan(title!.y + title!.height);
    await expect(detail.getByRole('heading', { name, exact: true })).not.toBeInViewport();
  }
  await checkA11y(page);
});

test.describe('the email of a user', () => {
  // The email not valid comes back as a 422, which the browser logs.
  test.use({ expectedErrors: [/status of 422/] });

  test('the admin sets the email of a user from its card', async ({ page, browserName }) => {
    const name = await newUser(page, `email-${browserName}`);
    await openCard(page, name);
    await page.getByRole('button', { name: 'Modifica email' }).click();
    const field = page.getByLabel('Indirizzo email (facoltativo)', { exact: true });
    const save = page.getByRole('button', { name: 'Salva l’email' });
    await expect(save).toBeDisabled();
    await field.fill('non-una-email');
    await save.click();
    await expect(field).toHaveAccessibleDescription(
      'Scrivi un indirizzo email valido, o lascia vuoto il campo.'
    );
    await checkA11y(page);
    await field.fill(`${name}@example.org`);
    await save.click();
    await expect(page.getByText(`Email salvata per ${name}.`)).toBeVisible();
    expect((await adminView(page, name))?.email).toBe(`${name}@example.org`);
    await expect(save).toBeHidden();
  });
});

test('a user deleted after the confirmation', async ({ page, browserName }) => {
  const name = await newUser(page, `elimina-${browserName}`);
  const track = await trackId(page, 'Blu');
  await openCard(page, name);
  await page.getByRole('button', { name: `Elimina ${name}` }).click();
  const dialog = page.getByRole('dialog', { name: `Eliminare ${name}?` });
  await expect(dialog).toBeVisible();
  await checkA11y(page);
  // Let a playback change reach the admin after the deletion but before its response.
  // The list should reload without requesting sessions from the deleted user's panel.
  const sessions: string[] = [];
  page.on('request', (request) => {
    const path = new URL(request.url()).pathname;
    if (path.endsWith('/sessions')) sessions.push(path);
  });
  await page.route('**/api/admin/users/*', async (route) => {
    const response = await route.fetch({ headers: origin });
    expect(response.status()).toBe(204);
    const reloaded = page.waitForResponse('**/api/admin/users');
    const played = await page.request.put('/api/me/now-playing', {
      data: { state: 'playing', track_id: track, position_ms: 0 },
      headers: origin
    });
    expect(played.status()).toBe(204);
    await reloaded;
    await route.fulfill({ response });
  });
  const deletion = page.waitForRequest('**/api/admin/users/*');
  await dialog.getByRole('button', { name: 'Elimina utente' }).click();
  await expect(page.getByText(`${name} eliminato.`)).toBeVisible();
  await expect(page.getByText('Nessun utente con questo nome.')).toBeVisible();
  await expect(page.getByText('Sei tu: non puoi cambiare il tuo ruolo.')).toBeVisible();
  expect(await adminView(page, name)).toBeUndefined();
  expect(sessions).not.toContain(new URL((await deletion).url()).pathname + '/sessions');
});

test('the admin cannot change its own role nor delete itself', async ({ page, browserName }) => {
  await newUser(page, `io-${browserName}`, 'admin');
  await page.goto('/settings/users');
  await expect(page.getByText('Sei tu: non puoi cambiare il tuo ruolo.')).toBeVisible();
  await expect(page.getByRole('radio', { name: /^Utente/ })).toBeDisabled();
  await expect(page.getByRole('switch', { name: 'Usare le funzioni AI' })).toBeDisabled();
  await expect(
    page.getByRole('button', { pressed: true, name: /\(tu\).*Amministratore.*Connesso ora/ })
  ).toBeVisible();
  await expect(page.getByRole('button', { name: /^Elimina / })).toHaveCount(0);
  await checkA11y(page);
});

test('a user who is not an admin cannot open the page', async ({ page, browserName }) => {
  const name = await newUser(page, `normale-${browserName}`);
  await signInAs(page, name);
  await page.goto('/settings/users');
  await expect(page).toHaveURL('/settings/preferences');
  await expect(page.getByRole('list', { name: 'Elenco utenti' })).toHaveCount(0);
  expect((await page.request.get('/api/admin/users')).status()).toBe(403);
  await checkA11y(page);
});
