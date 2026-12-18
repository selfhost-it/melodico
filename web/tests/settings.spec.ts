import { checkA11y, expect, signIn, test } from './fixtures';

// The settings page, in Italian. The browsers share the server: they
// save the same values, so they do not undo each other.
test.use({ locale: 'it-IT' });

test.beforeEach(async ({ page }) => {
  await signIn(page);
});

test('the backup settings are saved and stay after a reload', async ({ page }) => {
  await page.goto('/settings');
  await expect(page.getByRole('heading', { level: 1, name: 'Impostazioni' })).toBeVisible();
  const backup = page.getByRole('region', { name: 'Backup' });
  await expect(backup.getByRole('button', { name: 'Esegui ora' })).toBeVisible();
  await checkA11y(page);

  await backup.getByLabel('Orario del backup').fill('04:15');
  await backup.getByLabel('Copie da tenere').fill('9');
  await backup.getByRole('button', { name: 'Salva' }).click();
  await expect(page.getByText('Impostazioni salvate.')).toBeVisible();

  await page.reload();
  const again = page.getByRole('region', { name: 'Backup' });
  await expect(again.getByLabel('Orario del backup')).toHaveValue('04:15');
  await expect(again.getByLabel('Copie da tenere')).toHaveValue('9');
  await checkA11y(page);
});

test('a value out of range is not sent', async ({ page }) => {
  let sent = false;
  await page.route('**/api/admin/settings', (route) => {
    if (route.request().method() === 'PUT') sent = true;
    return route.fallback();
  });
  await page.goto('/settings');
  const backup = page.getByRole('region', { name: 'Backup' });
  await backup.getByLabel('Copie da tenere').fill('0');
  await backup.getByRole('button', { name: 'Salva' }).click();
  const valid = await backup
    .getByLabel('Copie da tenere')
    .evaluate((input: HTMLInputElement) => input.validity.valid);
  expect(valid).toBe(false);
  expect(sent).toBe(false);
});

test('the values of melodico.toml show without a field to change them', async ({ page }) => {
  await page.goto('/settings');
  const library = page.getByRole('region', { name: 'Libreria' });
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

  const server = page.getByRole('region', { name: 'Server' });
  await expect(server.getByText('Versione')).toBeVisible();
  await expect(server.getByText('Spazio usato')).toBeVisible();
  await expect(server.locator('input')).toHaveCount(0);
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
  await page.goto('/settings');
  const deezer = page.getByRole('region', { name: 'Deezer' });
  await expect(deezer.getByText('melodico non è affiliato a Deezer.')).toBeVisible();
  const toggle = deezer.getByRole('switch', { name: 'Deezer attivo' });
  await expect(toggle).toHaveAttribute('aria-checked', 'true');
  await toggle.click();
  await expect.poll(() => saved).toEqual({ deezer: { enabled: false } });
  await expect(toggle).toHaveAttribute('aria-checked', 'false');
});

test('a running scan shows its progress in Libreria, also on a phone', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  const running = { id: 8, partial: false, state: 'running', percent: 42, counters: {} };
  await page.route('**/api/library/scan', (route) => route.fulfill({ json: { running } }));
  await page.goto('/settings');
  const library = page.getByRole('region', { name: 'Libreria' });
  await expect(library.getByText('42%')).toBeVisible();
  await expect(
    library.getByRole('progressbar', { name: 'Avanzamento della scansione' })
  ).toBeVisible();
  await expect(library.getByRole('button', { name: 'Scansiona ora' })).toBeDisabled();
  await checkA11y(page);
});
