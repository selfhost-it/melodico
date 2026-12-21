import { newUser, password } from './accounts';
import { checkA11y, expect, homeHeading, test } from './fixtures';
import {
  backups,
  confirm,
  file,
  open,
  openServerSettings,
  progress,
  savedJob,
  simulateEvents,
  verification,
  visit
} from './restore-fixtures';
import { user } from './user';

test.use({ locale: 'it-IT', reducedMotion: 'reduce', expectedErrors: [/status of (404|409)/] });

test('no backup disables restore', async ({ page }) => {
  await visit(page, true);
  await expect(open(page)).toBeDisabled();
  const source = page.getByRole('group', { name: 'Ripristino Backup del server', exact: true });
  await expect(source).toHaveAttribute('aria-disabled', 'true');
  await expect(source).toHaveCSS('opacity', '0.5');
  await expect(source).toHaveCSS('cursor', 'not-allowed');
  await expect(source.getByText('Nessun backup ancora.', { exact: true })).toBeVisible();
  await checkA11y(page);
});

test('restore asks for confirmation and returns focus on Escape or Cancel', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await visit(page);
  const source = page.getByRole('group', { name: 'Ripristino Backup del server', exact: true });
  const summary = source.getByText(/^Ultimo backup: .* · copie tenute: 7$/);
  await expect(summary).toBeVisible();
  await open(page).click();
  const dialog = page.getByRole('alertdialog', { name: /Ripristinare il backup del server/ });
  await expect(dialog).toHaveAccessibleDescription(/Durante il ripristino nessuno può ascoltare/);
  const cancel = dialog.getByRole('button', { name: 'Annulla' });
  await expect(cancel).toBeFocused();
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
  await checkA11y(page);
  await page.keyboard.press('Escape');
  await expect(open(page)).toBeFocused();
  await open(page).click();
  await cancel.click();
  await expect(open(page)).toBeFocused();
  await open(page).click();
  const status = page.getByRole('status', { name: 'Ripristino' });
  await expect(status).toHaveText('');
  await confirm(page).click();
  await expect(status).toBeFocused();
  await expect(status).toHaveText('Ripristino in corso. Non chiudere la pagina.');
  await expect(progress(page)).toBeVisible();
  await expect(progress(page)).not.toHaveAttribute('aria-valuenow');
  await expect(progress(page).locator('div')).toHaveCSS('animation-name', 'none');
  await checkA11y(page);
});

for (const [status, message] of [
  [404, "Questo backup non c'è più: ricarica la pagina."],
  [409, 'È già in corso.']
] as const) {
  test(`restore reports HTTP ${status}`, async ({ page }) => {
    await visit(page);
    await page.route('**/api/admin/restore', (route) =>
      route.fulfill({
        status,
        json: { error: { code: status === 409 ? 'job_running' : 'not_found', message } }
      })
    );
    await open(page).click();
    await confirm(page).click();
    await expect(page.getByText(message)).toBeVisible();
    await expect(open(page)).toBeFocused();
    await checkA11y(page);
  });
}

test('confirmation reads the process ID again before sending the restore', async ({ page }) => {
  await visit(page);
  await open(page).click();
  await page.route('**/api/server/info*', async (route) => {
    const response = await route.fetch();
    const json = await response.json();
    json.admin.boot_id = 'fresh';
    json.admin.backups = backups;
    await route.fulfill({ response, json });
  });
  await confirm(page).click();
  await expect.poll(() => savedJob(page)).toEqual({ id: 48, file, bootId: 'fresh' });
  await expect(progress(page)).toBeVisible();
  await checkA11y(page);
});

for (const navigation of ['reload', 'tab switch']) {
  test(`a ${navigation} resumes the restore until the result is known`, async ({ page }) => {
    await simulateEvents(page);
    await expect.poll(() => savedJob(page)).toMatchObject({ id: 48, file });
    const leave = async () => {
      if (navigation === 'reload') return;
      await page.getByRole('tab', { name: 'Preferenze' }).click();
      await expect(page).toHaveURL('/settings/preferences');
    };
    const resume = async () => {
      if (navigation === 'reload') await page.reload();
      else await page.getByRole('tab', { name: 'Gestione libreria' }).click();
    };
    await leave();
    const resumed = page.waitForResponse(verification);
    await resume();
    const { admin } = await (await resumed).json();
    expect(admin.boot_id).toBe((await savedJob(page)).bootId);
    await expect(progress(page)).toBeVisible({ timeout: 15_000 });
    await expect(open(page)).toHaveCount(0);
    await checkA11y(page);
    await leave();
    await page.route('**/api/server/info*', async (route) => {
      const response = await route.fetch();
      const json = await response.json();
      Object.assign(json.admin, { backups, boot_id: 'next', restored_from: file });
      await route.fulfill({ response, json });
    });
    await resume();
    await expect(page.getByText('Ripristino completato. Il server si è riavviato.')).toBeVisible({
      timeout: 15_000
    });
    await expect(open(page)).toBeFocused();
    expect(await savedJob(page)).toBeNull();
    await checkA11y(page);
  });
}

test('Home settles the restore before a later unrelated restart', async ({ page }) => {
  await simulateEvents(page);
  const nav = page.getByRole('navigation', { name: 'Navigazione principale' });
  await nav.getByRole('link', { name: 'Home', exact: true }).click();
  await expect(page.getByRole('heading', { name: homeHeading })).toBeVisible();
  let settingsReads = 0;
  await page.route('**/api/admin/settings', async (route) => {
    settingsReads++;
    const response = await route.fetch();
    const json = await response.json();
    json.library = { scan_time: '02:35', watch: false, missing_days: 109 };
    json.backup = { time: '02:50', keep: 32 };
    await route.fulfill({ response, json });
  });
  await page.route(verification, async (route) => {
    const response = await route.fetch();
    const json = await response.json();
    Object.assign(json.admin, { boot_id: 'restored', restored_from: file });
    await route.fulfill({ response, json });
  });
  await page.evaluate(() => window.dispatchEvent(new Event('restart')));
  await expect(page.getByText('Ripristino completato. Il server si è riavviato.')).toBeVisible({
    timeout: 15_000
  });
  expect(await savedJob(page)).toBeNull();
  expect(settingsReads).toBe(0);
  await openServerSettings(page);
  await expect(open(page)).toBeFocused();
  expect(settingsReads).toBeGreaterThan(0);
  await expect(page.getByLabel('Orario della scansione notturna')).toHaveValue('02:35');
  await expect(page.getByRole('switch', { name: 'Controllo delle cartelle' })).not.toBeChecked();
  await expect(page.getByLabel('Giorni prima di eliminare i brani mancanti')).toHaveValue('109');
  await expect(page.getByLabel('Orario del backup')).toHaveValue('02:50');
  await expect(page.getByLabel('Copie da tenere')).toHaveValue('32');
  await nav.getByRole('link', { name: 'Home', exact: true }).click();
  await expect(page.getByRole('heading', { name: homeHeading })).toBeVisible();
  let checks = 0;
  await page.route('**/api/server/info*', async (route) => {
    if (route.request().url().includes('restore_job_id')) checks++;
    const response = await route.fetch();
    const json = await response.json();
    Object.assign(json.admin, { backups, boot_id: 'upgrade', restored_from: null });
    await route.fulfill({ response, json });
  });
  const refreshed = page.waitForResponse('**/api/server/info');
  await page.evaluate(() => window.dispatchEvent(new Event('restart')));
  await refreshed;
  await openServerSettings(page);
  await expect(open(page)).toBeEnabled();
  await checkA11y(page);
  expect(checks).toBe(0);
  await expect(page.getByText(/Il ripristino non è riuscito/)).toHaveCount(0);
});

test('signing out clears both stored and in-memory restore tracking', async ({ page }) => {
  await simulateEvents(page);
  const nav = page.getByRole('navigation', { name: 'Navigazione principale' });
  await nav.getByRole('button', { name: /Amministratore/ }).click();
  await page.getByRole('menuitem', { name: 'Esci' }).click();
  await expect(page).toHaveURL('/login');
  expect(await savedJob(page)).toBeNull();
  let checks = 0;
  await page.route(verification, (route) => {
    checks++;
    return route.fallback();
  });
  await page.getByLabel('Nome utente').fill(user.username);
  await page.getByLabel('Password', { exact: true }).fill(user.password);
  await page.getByRole('button', { name: 'Accedi', exact: true }).click();
  await openServerSettings(page);
  await expect(open(page)).toBeEnabled();
  await checkA11y(page);
  expect(checks).toBe(0);
});

for (const admin of [true, false]) {
  test(`a lost session resumes tracking only for an admin (admin: ${admin})`, async ({ page }) => {
    const account = admin ? user : { username: await newUser(page, 'restore'), password };
    await simulateEvents(page);
    const job = await savedJob(page);
    await page.context().clearCookies();
    await page.reload();
    await expect(page).toHaveURL(/\/login\?next=/);
    expect(await savedJob(page)).toEqual(job);
    let checks = 0;
    await page.route(verification, async (route) => {
      checks++;
      const response = await route.fetch();
      const json = await response.json();
      if (json.admin) Object.assign(json.admin, { boot_id: 'next', restored_from: file });
      await route.fulfill({ response, json });
    });
    await page.getByLabel('Nome utente').fill(account.username);
    await page.getByLabel('Password', { exact: true }).fill(account.password);
    await page.getByRole('button', { name: 'Accedi', exact: true }).click();
    const success = page.getByText('Ripristino completato. Il server si è riavviato.');
    if (admin) {
      await expect(success).toBeVisible({ timeout: 15_000 });
      await expect(open(page)).toBeFocused();
    } else {
      await expect(page).toHaveURL('/settings/preferences');
      await expect(success).toHaveCount(0);
      expect(checks).toBe(0);
    }
    await expect.poll(() => savedJob(page)).toBeNull();
    await checkA11y(page);
  });
}

test('a failed restore job ends progress without a restart', async ({ page }) => {
  await simulateEvents(page);
  await page.evaluate(() => window.dispatchEvent(new Event('fail-restore')));
  await expect(
    page.getByText('Il ripristino non è riuscito: i dati non sono cambiati.')
  ).toBeVisible();
  await expect(open(page)).toBeEnabled();
  await expect(open(page)).toBeFocused();
  await checkA11y(page);
});

for (const state of ['failed', 'cancelled']) {
  test(`reconnect recovers a ${state} restore without its completion event`, async ({ page }) => {
    await simulateEvents(page);
    const error = state === 'failed' ? 'backup from a newer melodico (unknown migration 99)' : null;
    await page.route(verification, async (route) => {
      const response = await route.fetch();
      const json = await response.json();
      json.admin.restore_job = { id: 48, state, error };
      await route.fulfill({ response, json });
    });
    await page.evaluate(() => window.dispatchEvent(new Event('restart')));
    const message = error
      ? `Il ripristino non è riuscito: i dati non sono cambiati. ${error}`
      : 'Ripristino annullato. I dati non sono cambiati.';
    await expect(page.getByText(message)).toBeVisible({ timeout: 15_000 });
    await expect(progress(page)).toHaveCount(0);
    await expect(open(page)).toBeFocused();
    expect(await savedJob(page)).toBeNull();
    await checkA11y(page);
  });
}

test.describe('transient verification failure', () => {
  test.use({ expectedErrors: [/status of (404|502)/] });

  test('a 502 keeps the job pending until a retry confirms the restore', async ({ page }) => {
    await simulateEvents(page);
    let checks = 0;
    await page.route(verification, async (route) => {
      if (++checks === 1) return route.fulfill({ status: 502, body: 'Bad Gateway' });
      const response = await route.fetch();
      const json = await response.json();
      Object.assign(json.admin, { boot_id: 'next', restored_from: file });
      await route.fulfill({ response, json });
    });
    const first = page.waitForResponse(verification);
    await page.evaluate(() => window.dispatchEvent(new Event('restart')));
    expect((await first).status()).toBe(502);
    await expect(progress(page)).toBeVisible();
    expect(await savedJob(page)).toMatchObject({ id: 48, file });
    await expect(page.getByText('Ripristino completato. Il server si è riavviato.')).toBeVisible({
      timeout: 15_000
    });
    expect(checks).toBe(2);
    expect(await savedJob(page)).toBeNull();
    await checkA11y(page);
  });
});

test('a reconnect to the same process keeps waiting for the real restart', async ({ page }) => {
  await simulateEvents(page);
  const job = await savedJob(page);
  // Only the restore check asks for this job. Ignore the general refresh on reconnect.
  const reconnected = page.waitForResponse(verification);
  await page.evaluate(() => window.dispatchEvent(new Event('restart')));
  const { admin } = await (await reconnected).json();
  expect(admin.boot_id).toBe(job.bootId);
  expect(admin.restored_from).toBeNull();
  await checkA11y(page);
  await expect(progress(page)).toBeVisible();
  await expect(page.getByText(/Il ripristino non è riuscito/)).toHaveCount(0);
  expect(await savedJob(page)).toEqual(job);
  await page.route(verification, async (route) => {
    const response = await route.fetch();
    const json = await response.json();
    Object.assign(json.admin, { boot_id: 'next', restored_from: file });
    await route.fulfill({ response, json });
  });
  await page.evaluate(() => window.dispatchEvent(new Event('restart')));
  await expect(page.getByText('Ripristino completato. Il server si è riavviato.')).toBeVisible({
    timeout: 15_000
  });
});

for (const restored of [true, false]) {
  test(`after reconnect the chosen snapshot was ${restored ? 'applied' : 'skipped'}`, async ({
    page
  }) => {
    await simulateEvents(page);
    await page.route('**/api/server/info*', async (route) => {
      const response = await route.fetch();
      const json = await response.json();
      json.admin.backups = backups;
      json.admin.boot_id = 'next';
      json.admin.restored_from = restored ? file : null;
      await route.fulfill({ response, json });
    });
    await page.evaluate(() => window.dispatchEvent(new Event('restart')));
    const message = restored
      ? 'Ripristino completato. Il server si è riavviato.'
      : 'Il ripristino non è riuscito: il server usa ancora i dati di prima.';
    await expect(page.getByText(message)).toBeVisible({ timeout: 15_000 });
    await expect(open(page)).toBeEnabled();
    await expect(open(page)).toBeFocused();
    await checkA11y(page);
  });
}
