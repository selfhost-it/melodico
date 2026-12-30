import { newUser } from './accounts';
import { checkA11y, expect, signIn, test } from './fixtures';

// The settings page, in Italian. The browsers share the server: they
// save the same values, so they do not undo each other.
test.use({ locale: 'it-IT', expectedErrors: [/status of 422/] });

test.beforeEach(async ({ page }) => {
  await signIn(page);
});

test('the backup settings are saved and stay after a reload', async ({ page }) => {
  await page.goto('/settings/configuration');
  await expect(page.getByRole('heading', { level: 1, name: 'Impostazioni' })).toBeVisible();
  const backup = page.getByRole('region', { name: 'Backup' });
  await expect(backup.getByRole('button', { name: 'Esegui ora' })).toBeVisible();
  await checkA11y(page);

  await backup.getByLabel('Orario del backup').fill('04:15');
  await backup.getByLabel('Copie da tenere').fill('9');
  await backup.getByRole('button', { name: 'Salva impostazioni' }).click();
  await expect(page.getByText('Impostazioni salvate.')).toBeVisible();

  await page.reload();
  const again = page.getByRole('region', { name: 'Backup' });
  await expect(again.getByLabel('Orario del backup')).toHaveValue('04:15');
  await expect(again.getByLabel('Copie da tenere')).toHaveValue('9');
  await checkA11y(page);
});

test('a local error identifies the range and keeps all backup edits', async ({ page }) => {
  let sent = false;
  await page.route('**/api/admin/settings', (route) => {
    if (route.request().method() === 'PUT') sent = true;
    return route.fallback();
  });
  await page.goto('/settings/configuration');
  const backup = page.getByRole('region', { name: 'Backup' });
  const time = backup.getByLabel('Orario del backup');
  const copies = backup.getByLabel('Copie da tenere');
  await time.fill('04:15');
  await copies.fill('0');
  await backup.getByRole('button', { name: 'Salva impostazioni' }).click();
  await expect(page.getByText('Alcuni valori non sono validi.')).toBeVisible();
  await expect(time).toHaveValue('04:15');
  await expect(copies).toHaveValue('0');
  await expect(copies).toBeFocused();
  await expect(copies).toHaveAttribute('aria-invalid', 'true');
  await expect(copies).toHaveAccessibleDescription(
    'Per «Copie da tenere» inserisci un numero intero da 1 a 365.'
  );
  expect(sent).toBe(false);
  await checkA11y(page);
  await copies.fill('365');
  await expect(copies).not.toHaveAttribute('aria-invalid', 'true');
  await expect(copies).toHaveAccessibleDescription('');
});

test.describe('English library settings', () => {
  test.use({ locale: 'en-US' });

  test('marks both invalid fields and focuses the first until corrected', async ({ page }) => {
    await page.goto('/settings/configuration');
    const library = page.getByRole('region', { name: 'Library', exact: true });
    const time = library.getByLabel('Time of the nightly scan');
    const days = library.getByLabel('Days to keep missing tracks');
    const save = library.getByRole('button', { name: 'Save settings' });
    await time.fill('');
    await days.fill('3651');
    await save.click();
    await expect(time).toBeFocused();
    await expect(time).toHaveAttribute('aria-invalid', 'true');
    await expect(time).toHaveAccessibleDescription(
      'Enter a time between 00:00 and 23:59 for “Time of the nightly scan”.'
    );
    await expect(days).toHaveAttribute('aria-invalid', 'true');
    await expect(days).toHaveAccessibleDescription(
      'Enter a whole number from 0 to 3650 for “Days to keep missing tracks”.'
    );
    await time.fill('02:15');
    await save.click();
    await expect(time).not.toHaveAttribute('aria-invalid', 'true');
    await expect(time).toHaveValue('02:15');
    await expect(days).toBeFocused();
    await expect(days).toHaveValue('3651');
    await checkA11y(page);
  });
});

test('the values of melodico.toml show without a field to change them', async ({ page }) => {
  await page.goto('/settings/configuration');
  const library = page.getByRole('region', { name: 'Libreria', exact: true });
  for (const [label, path] of [
    ['Cartella della musica', '/music'],
    ['Cartella degli audiolibri', '/books']
  ]) {
    const row = library.locator('dl > div').filter({ hasText: label });
    await expect(row.locator('dt')).toHaveText(label);
    await expect(row.locator('dt')).toBeVisible();
    await expect(row.locator('dd')).toContainText(path);
    await expect(row.getByText('leggibile', { exact: true })).toBeVisible();
  }
  await expect(library.getByText(/melodico\.toml/)).toBeVisible();
  await expect(library.locator('dl input')).toHaveCount(0);
  await expect(library.getByText('Controllo ora')).toBeVisible();

  await checkA11y(page);
});

test('the Deezer switch saves at once', async ({ page }) => {
  let saved: unknown;
  await page.route('**/api/admin/settings', async (route) => {
    if (route.request().method() !== 'PUT') return route.fallback();
    saved = route.request().postDataJSON();
    const current = await (await page.request.get('/api/admin/settings')).json();
    return route.fulfill({ json: { ...current, deezer: { enabled: false } } });
  });
  await page.goto('/settings/services');
  const deezer = page.getByRole('region', { name: 'Deezer' });
  await expect(deezer.getByText('melodico non è affiliato a Deezer.')).toBeVisible();
  const monitor = page.getByRole('article', { name: 'Deezer' });
  await expect(monitor.getByText('Attivo')).toBeVisible();
  const toggle = deezer.getByRole('switch', { name: 'Deezer attivo' });
  await expect(toggle).toHaveAttribute('aria-checked', 'true');
  await toggle.click();
  await expect.poll(() => saved).toEqual({ deezer: { enabled: false } });
  await expect(toggle).toHaveAttribute('aria-checked', 'false');
  await expect(monitor.getByText('Spento', { exact: true })).toBeVisible();
  await checkA11y(page);
});

test('a running scan shows its progress in Library health, also on a phone', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  const running = { id: 8, partial: false, state: 'running', percent: 42, counters: {} };
  let started = false;
  await page.route('**/api/library/scan', (route) => {
    if (route.request().method() === 'POST') {
      started = true;
      return route.fulfill({ status: 202, json: { job_id: running.id } });
    }
    return route.fulfill({ json: { running: started ? running : null } });
  });
  await page.goto('/settings/library');
  const library = page.getByRole('region', { name: 'Salute della libreria', exact: true });
  await library.getByRole('button', { name: 'Scansiona ora' }).click();
  await expect(page.getByText('Scansione avviata.')).toBeVisible();
  await expect(library.getByText('Scansione in corso 42%')).toBeVisible();
  await expect(
    library.getByRole('progressbar', { name: 'Avanzamento della scansione' })
  ).toHaveAttribute('aria-valuenow', '42');
  await expect(library.getByRole('button', { name: 'Scansiona ora' })).toBeDisabled();
  await checkA11y(page);
});

test('tabs follow the keyboard, show badges and check connections once', async ({ page }) => {
  await newUser(page, 'keyboard', 'admin');
  let checks = 0;
  await page.route('**/api/admin/connections', (route) => {
    checks++;
    return route.fulfill({
      json: [{ name: 'oidc', variables: [], state: 'error', message: 'Offline' }]
    });
  });
  await page.goto('/settings');
  const bar = page.getByRole('tablist', { name: 'Sezioni delle impostazioni' });
  const tabs = bar.getByRole('tab');
  await expect(tabs).toHaveCount(5);
  for (const [i, name] of [
    /^Preferenze$/,
    /^Gestione libreria$/,
    /^Configurazione$/,
    /^AI e servizi Da controllare$/,
    /^Utenti \d+$/
  ].entries()) {
    await expect(tabs.nth(i)).toHaveAccessibleName(name);
  }
  await expect(tabs.first()).toHaveAttribute('aria-selected', 'true');
  await tabs.first().focus();
  for (const [i, name] of ['library', 'configuration', 'services', 'users'].entries()) {
    await page.keyboard.press('ArrowRight');
    await expect(page).toHaveURL('/settings/' + name);
    await expect(tabs.nth(i + 1)).toBeFocused();
    await expect(tabs.nth(i + 1)).toHaveAttribute('aria-selected', 'true');
  }
  await page.keyboard.press('Tab');
  await expect(page.getByRole('tabpanel')).toBeFocused();
  await checkA11y(page);
  expect(checks).toBe(1);
});

test('server space is only requested when opening details', async ({ page }) => {
  let walks = 0;
  page.on('request', (request) => {
    if (request.url().includes('data_used=true')) walks++;
  });
  await page.goto('/settings/library');
  await expect(page.locator('main').getByText('Server online')).toBeVisible();
  const button = page.getByRole('button', { name: 'Dettagli del server' });
  const details = page.locator('#settings-server-details');
  await expect(button).toHaveAttribute('aria-expanded', 'false');
  await expect(details).toBeHidden();
  expect(walks).toBe(0);
  await button.click();
  await expect(button).toHaveAttribute('aria-expanded', 'true');
  await expect(details.getByText('Spazio usato')).toBeVisible();
  await expect(details.locator('input')).toHaveCount(0);
  await expect.poll(() => walks).toBe(1);
  await checkA11y(page);
  await button.click();
  await expect(details).toBeHidden();
});

test('non-admins see their preferences and no admin requests', async ({ page }) => {
  await newUser(page, 'personal');
  const asked: string[] = [];
  page.on('request', (r) => {
    if (r.url().includes('/api/admin/')) asked.push(r.url());
  });
  await page.goto('/settings/users');
  await expect(page).toHaveURL('/settings/preferences');
  await expect(page.getByRole('heading', { name: 'Aspetto' })).toBeVisible();
  await expect(page.locator('main').getByText('Server online')).toBeVisible();
  await expect(page.getByRole('tablist')).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Dettagli del server' })).toHaveCount(0);
  await checkA11y(page);
  expect(asked).toEqual([]);
});

test('Library saves only its section and resets all fields after a 422', async ({ page }) => {
  const original = await (await page.request.get('/api/admin/settings')).json();
  let saved: unknown;
  let reject = false;
  await page.route('**/api/admin/settings', async (route) => {
    if (route.request().method() !== 'PUT') return route.fallback();
    const data = route.request().postDataJSON();
    saved = data;
    if (reject)
      return route.fulfill({
        status: 422,
        json: { error: { code: 'invalid_request', message: 'invalid' } }
      });
    return route.fulfill({ json: { ...original, ...data } });
  });
  await page.goto('/settings/configuration');
  const library = page.getByRole('region', { name: 'Libreria', exact: true });
  const time = library.getByLabel('Orario della scansione notturna');
  const days = library.getByLabel('Giorni di conservazione dei brani mancanti');
  const watch = library.getByRole('switch');
  const save = library.getByRole('button', { name: 'Salva impostazioni' });
  await time.fill('04:44');
  await days.fill('52');
  await watch.click();
  await save.click();
  await expect(page.getByText('Impostazioni salvate.')).toBeVisible();
  expect(saved).toEqual({
    library: { scan_time: '04:44', missing_days: 52, watch: !original.library.watch }
  });
  reject = true;
  await time.fill('03:00');
  await days.fill('10');
  await watch.click();
  await save.click();
  await expect(page.getByText('Alcuni valori non sono validi.')).toBeVisible();
  await expect(time).toHaveValue('04:44');
  await expect(days).toHaveValue('52');
  await expect(watch).toHaveAttribute('aria-checked', String(!original.library.watch));
});

test('Run now writes a finished snapshot', async ({ page, browserName }) => {
  // The server and its backup job are shared by all three browsers.
  test.skip(browserName !== 'chromium');
  await page.goto('/settings/configuration');
  const backup = page.getByRole('region', { name: 'Backup' });
  const before = await (await page.request.get('/api/server/info')).json();
  const started = page.waitForResponse('**/api/admin/backup');
  await backup.getByRole('button', { name: 'Esegui ora' }).click();
  expect((await started).status()).toBe(202);
  await expect(page.getByText('Backup avviato.')).toBeVisible();
  await expect
    .poll(async () => {
      const info = await (await page.request.get('/api/server/info')).json();
      if (info.admin.last_backup === before.admin.last_backup) return undefined;
      return info.admin.backups.latest?.file;
    })
    .toMatch(/^melodico-\d{8}-\d{4}\.db$/);
  const status = backup.getByRole('status', { name: 'Stato del backup' });
  await expect(status).toBeVisible();
  await expect(status).toHaveText(/^Ultimo backup: (oggi|ieri), \d\d:\d\d$/);
  await checkA11y(page);
});

test.describe('the scan button', () => {
  // Another browser may have started a scan at the same time.
  test.use({ expectedErrors: [/status of 409/] });

  test('starts a scan and shows when it ended', async ({ page }) => {
    await page.goto('/settings/library');
    const library = page.getByRole('region', { name: 'Salute della libreria', exact: true });
    const scan = library.getByRole('button', { name: 'Scansiona ora' });
    const started = page.waitForResponse(
      (r) => r.url().endsWith('/api/library/scan') && r.request().method() === 'POST'
    );
    await scan.click();
    expect([202, 409]).toContain((await started).status());
    await expect(
      library.getByText(/^Ultima scansione completa riuscita · (oggi|ieri), \d\d:\d\d$/)
    ).toBeVisible({
      timeout: 30_000
    });
  });
});
