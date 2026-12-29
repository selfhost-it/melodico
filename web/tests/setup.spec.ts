import type { Page } from '@playwright/test';
import { checkA11y, expect, homeHeading, test } from './fixtures';
import {
  create,
  creates,
  english,
  fillAdmin,
  musicOnly,
  refusal,
  start,
  toAdmin,
  waiting
} from './setup-steps';
import { user } from './user';

// The setup of the first start, steps 1 and 3: the code, the language, the
// admin, and the errors on the way. The folders and the scan: setup-folders.spec.ts.
test.use({ locale: 'it-IT' });

test.describe('a server waiting for its first admin', () => {
  test.beforeEach(async ({ page }) => waiting(page));

  test('welcomes, with the code, the language, the address and the version', async ({ page }) => {
    await page.goto('/setup');
    await expect(page).toHaveTitle('Primo avvio – melodico');
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Benvenuto in melodico');
    await expect(
      page.getByRole('navigation', { name: 'Passi della configurazione' })
    ).toBeVisible();
    const places = page.getByRole('list', { name: 'Dove trovi il codice' }).getByRole('listitem');
    await expect(places).toHaveText([
      /Docker.*\(deploy\/\):.*docker compose logs melodico \| grep 'Setup code'/,
      /Linux con systemd o NixOS.*sudo journalctl -u melodico \| grep 'Setup code' \| tail -1/,
      /Portainer o un’altra interfaccia.*cerca «Setup code»\./
    ]);
    await expect(places.locator('svg')).toHaveCount(3);
    await expect(page.getByText('prendi l’ultimo')).toBeVisible();
    await expect(page.getByText('Dimostra che hai accesso al server')).toBeVisible();
    // What to prepare, then where the code is, then its field.
    const tops = [
      page.getByText('Prima di iniziare, prepara'),
      places.first(),
      places.last(),
      page.getByLabel('Codice di setup')
    ].map(async (part) => (await part.boundingBox())!.y);
    const order = await Promise.all(tops);
    expect(order).toEqual([...order].sort((a, b) => a - b));
    const host = new URL(page.url()).host;
    await expect(page.getByText(`Configurazione iniziale · ${host}`)).toBeVisible();
    await expect(page.getByText('Versione')).toBeVisible();
    await checkA11y(page);
    await page.getByRole('button', { name: 'Inizia' }).click();
    await expect(page.getByText('Scrivi il codice di setup.')).toBeVisible();
    // The language applies at once, and only to this page.
    await english(page);
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Welcome to melodico');
    await expect(page.getByRole('button', { name: 'Start' })).toBeVisible();
    await expect(page.getByText('Linux with systemd or NixOS')).toBeVisible();
    await expect(
      page.getByText("sudo journalctl -u melodico | grep 'Setup code' | tail -1")
    ).toBeVisible();
    await expect(page.getByRole('list', { name: 'Where to find the code' })).toContainText(
      'Portainer or another interface'
    );
    await checkA11y(page);
  });

  test('the address of the server opens the setup, with a clean console', async ({ page }) => {
    const asked: string[] = [];
    page.on('request', (request) => asked.push(new URL(request.url()).pathname));
    await page.goto('/');
    await expect(page).toHaveURL(/\/setup$/);
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Benvenuto in melodico');
    expect(asked).not.toContain('/api/auth/me');
    expect(asked).not.toContain('/api/me/prefs');
  });

  test('ticks the rules of the admin as they are met', async ({ page }) => {
    let created = false;
    await page.route('**/api/setup', (route) => {
      created = true;
      return route.fulfill({ json: {} });
    });
    await toAdmin(page);
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Crea l’amministratore');
    await expect(page.getByLabel('Indirizzo email (facoltativo)')).toHaveAccessibleDescription(
      'Usa lo stesso indirizzo del tuo account Authentik: melodico lo usa per collegare i due accessi.'
    );
    await expect(
      page.getByText(
        /^Chi accede con Authentik entra in questo account se l’indirizzo email è lo stesso\./
      )
    ).toHaveText(/della documentazione di melodico\.$/);
    const rules = page.getByRole('list', { name: 'Requisiti' }).getByRole('listitem');
    await expect(rules).toHaveText([
      /Un nome utente.*da fare/,
      /Un indirizzo email valido, se lo scrivi.*fatto/,
      /Una password da 10 a 128 caratteri, diversa dal nome utente.*da fare/,
      /Le due password sono uguali.*da fare/
    ]);
    await fillAdmin(page, 'giulia', 'giulia');
    await expect(rules).toHaveText([/fatto/, /da fare/, /da fare/, /fatto/]);
    await expect(page.getByText('Completa i requisiti.')).toBeVisible();
    await checkA11y(page);
    // Enter sends the form, which goes nowhere until the rules are met.
    await page.getByLabel('Ripeti la password').press('Enter');
    await expect(page.getByRole('button', { name: 'Crea l’account' })).toBeDisabled();
    expect(created).toBe(false);
    await fillAdmin(page, '', 'notte-di-vinile');
    await expect(rules).toHaveText([/fatto/, /fatto/, /fatto/, /fatto/]);
    await expect(page.getByText('Completa i requisiti.')).toBeHidden();
    // Back to the folders and forward again keep what was written.
    await page.getByRole('button', { name: 'Indietro' }).click();
    await page.getByRole('button', { name: 'Continua' }).click();
    await expect(page.getByLabel('Nome utente')).toHaveValue('giulia');
  });

  test('creates the admin, saves the email and opens the library', async ({ page }) => {
    const sent = await creates(page);
    let profile: unknown;
    await page.route('**/api/me/profile', async (route) => {
      profile = route.request().postDataJSON();
      await route.fulfill({ json: {} });
    });
    await toAdmin(page, 'abcd-efgh');
    await fillAdmin(page, 'giulia@casa.lan');
    await create(page);
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Tutto pronto');
    await expect(page.getByText('giulia@casa.lan')).toBeVisible();
    await page.getByRole('button', { name: 'Apri la libreria' }).click();
    await expect(page.getByRole('heading', { level: 1, name: homeHeading })).toBeVisible();
    expect(sent()).toEqual({ code: 'abcd-efgh', username: 'giulia', password: 'notte-di-vinile' });
    expect(profile).toEqual({ display_name: 'giulia', email: 'giulia@casa.lan' });
  });

  test.describe('with errors', () => {
    test.use({ expectedErrors: [/status of (401|500)/] });

    test('a wrong code stays at step 1', async ({ page }) => {
      await page.route('**/api/setup/check', (route) =>
        route.fulfill(refusal(401, 'invalid_setup_code'))
      );
      await start(page);
      await expect(page.getByRole('alert')).toHaveText(
        'Codice di setup non valido. Copialo dal log del server.'
      );
      await expect(page.getByRole('heading', { level: 1 })).toHaveText('Benvenuto in melodico');
      await checkA11y(page);
      // The message follows the language.
      await english(page);
      await expect(page.getByRole('alert')).toHaveText(
        'Wrong setup code. Copy it from the log of the server.'
      );
    });

    test('a code changed by a restart goes back to step 1', async ({ page }) => {
      await page.route('**/api/setup', (route) =>
        route.fulfill(refusal(401, 'invalid_setup_code'))
      );
      await toAdmin(page);
      await fillAdmin(page);
      await create(page);
      await expect(page.getByRole('alert')).toHaveText(
        'Il codice di setup è cambiato perché il server si è riavviato. Copia il nuovo codice dal log.'
      );
      await expect(page.getByRole('heading', { level: 1 })).toHaveText('Benvenuto in melodico');
      await expect(page.getByLabel('Codice di setup')).toHaveValue('');
      await checkA11y(page);
    });

    test('an email not saved leaves the admin created', async ({ page }) => {
      await creates(page);
      await page.route('**/api/me/profile', (route) => route.fulfill({ status: 500, body: '' }));
      await toAdmin(page);
      await fillAdmin(page, 'giulia@casa.lan');
      await create(page);
      await expect(page.getByRole('alert')).toHaveText(
        'L’account è stato creato, ma l’email non è stata salvata. Aggiungila dal tuo profilo.'
      );
      await expect(page.getByRole('heading', { level: 1 })).toHaveText('Tutto pronto');
      await expect(page.getByText('giulia@casa.lan')).toBeHidden();
      await checkA11y(page);
      await page.getByRole('button', { name: 'Apri la libreria' }).click();
      await expect(page.getByRole('heading', { level: 1, name: homeHeading })).toBeVisible();
    });
  });
});

test.describe('someone else is first', () => {
  test.use({ expectedErrors: [/status of 409/] });

  /** The server info says needs_setup until the setup is done, as the server would. */
  async function race(page: Page, path: string) {
    let waiting = true;
    await page.route('**/api/server/info', async (route) => {
      const response = await route.fetch();
      await route.fulfill({ response, json: { ...(await response.json()), needs_setup: waiting } });
    });
    await page.route('**/api/setup/check', (route) => route.fulfill({ json: musicOnly }));
    await page.route(path, (route) => {
      waiting = false;
      return route.fulfill(refusal(409, 'setup_done'));
    });
  }

  for (const [when, path] of [
    ['at the code', '**/api/setup/check'],
    ['at the folders', '**/api/setup/folders'],
    ['at the admin', '**/api/setup']
  ]) {
    test(`${when}: the sign-in page opens, and stays`, async ({ page }) => {
      await race(page, path);
      await start(page);
      if (path.endsWith('/folders')) await page.getByRole('button', { name: 'Sfoglia' }).click();
      if (path.endsWith('/setup')) {
        await page.getByRole('button', { name: 'Continua' }).click();
        await fillAdmin(page);
        await create(page);
      }
      await expect(page).toHaveURL(/\/login$/);
      await expect(page.getByRole('heading', { level: 1, name: 'Accedi' })).toBeVisible();
      // With the stale info the sign-in page went straight back to the setup: give it the time to.
      await page.waitForTimeout(500);
      await expect(page).toHaveURL(/\/login$/);
    });
  }
});

test.describe('a server out of reach', () => {
  test.use({ expectedErrors: [/status of 502/] });

  test('says so', async ({ page }) => {
    await page.route('**/api/server/info', (route) => route.fulfill({ status: 502, body: '' }));
    await page.goto('/setup');
    // The query tries twice more first, 1 s and 2 s apart.
    await expect(page.getByRole('alert')).toHaveText(
      'Server non raggiungibile. Controlla la connessione e riprova.',
      { timeout: 15_000 }
    );
    await checkA11y(page);
  });
});

test('once the setup is done the route opens the sign-in page', async ({ page }) => {
  await page.goto('/setup');
  await expect(page).toHaveURL(/\/login$/);
  await expect(page.getByRole('heading', { level: 1, name: 'Accedi' })).toBeVisible();
  // The admin of the test server signs in there.
  await page.getByLabel('Nome utente').fill(user.username);
  await page.getByLabel('Password', { exact: true }).fill(user.password);
  await page.getByRole('button', { name: 'Accedi', exact: true }).click();
  await expect(page.getByRole('heading', { level: 1, name: homeHeading })).toBeVisible();
});
