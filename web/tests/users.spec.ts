import type { Page } from '@playwright/test';
import { newUser, signInAs } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { trackId } from './library';

// The Users page of the admins, in Italian. Each test has users
// of its own: the browsers run side by side on the same server.
test.use({ locale: 'it-IT' });

const origin = { 'sec-fetch-site': 'same-origin' };

/**
 * Signs `page` in as an admin of its own and opens the card of `name`. Not the shared admin: its
 * hundreds of sessions over a run fill its own card, which /users opens first, and slow axe.
 */
async function openCard(page: Page, name: string): Promise<void> {
  await newUser(page, `gestore-${Math.random().toString(36).slice(2, 8)}`, 'admin');
  await page.goto('/users');
  await page.getByLabel('Cerca utente').fill(name);
  await page
    .getByRole('list', { name: 'Elenco utenti' })
    .getByRole('button', { name: new RegExp(name) })
    .click();
  await expect(page.getByRole('heading', { level: 2, name })).toBeVisible();
}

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
  await expect(page.getByText('Come previsto dal ruolo Utente')).toBeVisible();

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
  await expect(page.getByText('Personalizzati rispetto al ruolo')).toBeVisible();
  await page
    .getByRole('group', { name: 'Qualità massima in streaming' })
    .getByRole('button', { name: '128 kbps' })
    .click();

  const bar = page.getByRole('region', { name: `Modifiche non salvate per ${name}` });
  await expect(bar).toBeVisible();
  await checkA11y(page);
  await bar.getByRole('button', { name: 'Salva' }).click();
  await expect(page.getByText(`Modifiche salvate per ${name}. Valgono da subito.`)).toBeVisible();
  await expect(bar).toBeHidden();
  expect(await adminView(page, name)).toMatchObject({
    role: 'listener',
    permissions: ['app_access', 'use_ai'],
    max_quality: '128'
  });

  // "Annulla" drops a draft.
  await page.getByRole('switch', { name: 'Accesso dalle app' }).click();
  await bar.getByRole('button', { name: 'Annulla' }).click();
  await expect(bar).toBeHidden();
  await expect(page.getByRole('switch', { name: 'Accesso dalle app' })).toBeChecked();
});

test('a link for a new password, and the devices signed out', async ({
  page,
  playwright,
  baseURL,
  browserName
}) => {
  const name = await newUser(page, `dispositivi-${browserName}`);
  // An API client alone, with no page: one browser process less on the machine.
  const phone = { request: await playwright.request.newContext({ baseURL }) };
  await signInAs(phone, name);
  // The clipboard of the test: the browsers grant its permission differently (keys.spec.ts).
  await page.addInitScript(() => {
    const clipboard = {
      writeText: async (text: string) =>
        void ((window as { copied?: string } & Window).copied = text)
    };
    Object.defineProperty(navigator, 'clipboard', { value: clipboard, configurable: true });
  });
  await openCard(page, name);

  await page.getByRole('button', { name: 'Crea un link per scegliere una nuova password' }).click();
  await expect(
    page.getByText(`Creato un link per scegliere una nuova password per ${name}. Vale 24 ore.`)
  ).toBeVisible();
  const link = page.getByLabel('Link per la nuova password');
  await expect(link).toHaveValue(/^https?:\/\/.+\/reset-password\//);
  await page.getByRole('button', { name: 'Copia', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Copiato', exact: true })).toBeVisible();
  expect(await page.evaluate(() => (window as { copied?: string } & Window).copied)).toBe(
    await link.inputValue()
  );

  const devices = page.getByRole('region', { name: 'Dispositivi connessi' });
  await expect(devices.getByRole('listitem')).not.toHaveCount(0);
  await checkA11y(page);
  await devices.getByRole('button', { name: 'Disconnetti da tutti i dispositivi' }).click();
  await expect(page.getByText(`${name} è stato disconnesso da tutti i dispositivi.`)).toBeVisible();
  await expect(devices.getByText('Nessun dispositivo connesso.')).toBeVisible();
  expect((await phone.request.get('/api/auth/me')).status()).toBe(401);
  await phone.request.dispose();
});

test('one device signed out at a time, from the keyboard: an app key, then a session', async ({
  page,
  playwright,
  baseURL,
  browserName
}) => {
  const name = await newUser(page, `uno-${browserName}`);
  const phone = { request: await playwright.request.newContext({ baseURL }) };
  await signInAs(phone, name);
  const app = `Substreamer ${browserName}`;
  const created = await phone.request.post('/api/me/app-keys', {
    data: { name: app },
    headers: origin
  });
  expect(created.status()).toBe(201);
  const { key } = (await created.json()) as { key: string };
  await openCard(page, name);

  const rows = page.getByRole('region', { name: 'Dispositivi connessi' }).getByRole('listitem');
  await expect(rows.filter({ hasText: app })).toHaveCount(1);
  const before = await rows.count();
  await rows.getByRole('button', { name: `Disconnetti ${app}` }).focus();
  await page.keyboard.press('Enter');
  await expect(page.getByText(`Disconnesso: ${app}.`)).toBeVisible();
  await expect(rows).toHaveCount(before - 1);
  const ping = await phone.request.get(`/rest/ping?f=json&v=1.16.1&c=e2e&apiKey=${key}`);
  expect((await ping.json())['subsonic-response'].status).toBe('failed');

  // A session: its name is the browser of the client, or "Dispositivo sconosciuto".
  const session = rows.first().getByRole('button', { name: /^Disconnetti / });
  const device = (await session.getAttribute('aria-label'))!.replace(/^Disconnetti /, '');
  await session.focus();
  await page.keyboard.press('Enter');
  await expect(page.getByText(`Disconnesso: ${device}.`)).toBeVisible();
  await expect(rows).toHaveCount(before - 2);
  await checkA11y(page);
  await phone.request.dispose();
});

test.describe('the email of a user', () => {
  // The email not valid comes back as a 422, which the browser logs.
  test.use({ expectedErrors: [/status of 422/] });

  test('the admin sets the email of a user from its card', async ({ page, browserName }) => {
    const name = await newUser(page, `email-${browserName}`);
    await openCard(page, name);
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
    await expect(save).toBeDisabled();
  });
});

test('a user linked to Authentik gets a new password link only with a local password', async ({
  page,
  browserName
}) => {
  const name = await newUser(page, `collegato-${browserName}`);
  // No Authentik in these tests: the server says the user is linked.
  let local = true;
  await page.route('**/api/admin/users', async (route) => {
    const response = await route.fetch();
    const body = (await response.json()) as { users: { username: string }[] };
    for (const user of body.users) {
      if (user.username === name) Object.assign(user, { oidc: true, local_password: local });
    }
    await route.fulfill({ response, json: body });
  });
  await openCard(page, name);
  const reset = page.getByRole('button', { name: 'Crea un link per scegliere una nuova password' });
  await expect(reset).toBeVisible();
  // Authentik sets the email of a linked user.
  await expect(page.getByRole('button', { name: 'Salva l’email' })).toBeHidden();
  await checkA11y(page);
  local = false;
  await page.reload();
  await page.getByLabel('Cerca utente').fill(name);
  await page
    .getByRole('list', { name: 'Elenco utenti' })
    .getByRole('button', { name: new RegExp(name) })
    .click();
  await expect(page.getByRole('heading', { level: 2, name })).toBeVisible();
  await expect(reset).toBeHidden();
});

test('a user deleted after the confirmation', async ({ page, browserName }) => {
  const name = await newUser(page, `elimina-${browserName}`);
  const track = await trackId(page, 'Blu');
  await openCard(page, name);
  await page
    .getByRole('region', { name: `Elimina ${name}` })
    .getByRole('button', { name: 'Elimina utente' })
    .click();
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
  await expect(page.getByText(`${name} è stato eliminato.`)).toBeVisible();
  await expect(page.getByText('Nessun utente con questo nome.')).toBeVisible();
  await expect(page.getByText('Sei tu: non puoi cambiare il tuo ruolo.')).toBeVisible();
  expect(await adminView(page, name)).toBeUndefined();
  expect(sessions).not.toContain(new URL((await deletion).url()).pathname + '/sessions');
});

test('the admin cannot change its own role nor delete itself', async ({ page, browserName }) => {
  await newUser(page, `io-${browserName}`, 'admin');
  await page.goto('/users');
  await expect(page.getByText('Sei tu: non puoi cambiare il tuo ruolo.')).toBeVisible();
  await expect(page.getByRole('radio', { name: /^Utente/ })).toBeDisabled();
  await expect(page.getByRole('button', { name: 'Elimina utente' })).toHaveCount(0);
  await checkA11y(page);
});

test('a user who is not an admin cannot open the page', async ({ page, browserName }) => {
  const name = await newUser(page, `normale-${browserName}`);
  await signInAs(page, name);
  await page.goto('/users');
  await expect(page.getByText('Solo un amministratore gestisce gli utenti.')).toBeVisible();
  await expect(page.getByRole('list', { name: 'Elenco utenti' })).toHaveCount(0);
  expect((await page.request.get('/api/admin/users')).status()).toBe(403);
  await checkA11y(page);
});

test('"Connessi ora" follows the player of another user', async ({
  page,
  playwright,
  baseURL,
  browserName
}) => {
  const name = await newUser(page, `ascolta-${browserName}`);
  const id = await trackId(page, 'Blu');
  // The player of the other user is an API client alone, with no page.
  const player = { request: await playwright.request.newContext({ baseURL }) };
  await signInAs(player, name);
  await newUser(page, `vede-${browserName}`, 'admin');
  await page.goto('/users');
  const online = page.getByRole('region', { name: 'Connessi ora' });
  await expect(online).toBeVisible();

  const play = (state: string) =>
    player.request.put('/api/me/now-playing', {
      data: { state, track_id: id, position_ms: 0 },
      headers: origin
    });
  expect((await play('playing')).status()).toBe(204);
  const row = online.getByRole('listitem').filter({ hasText: name });
  await expect(row).toContainText('In riproduzione');
  await expect(row).toContainText('Blu');
  await checkA11y(page);
  expect((await play('paused')).status()).toBe(204);
  await expect(row).toContainText('In pausa');
  await play('stopped');
  await player.request.dispose();
});
