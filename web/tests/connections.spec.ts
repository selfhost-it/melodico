import { checkA11y, expect, signIn, test } from './fixtures';

// Settings → Monitoring, in Italian. The server of the tests has no OIDC:
// the other two states come from answers made up here.
test.use({ locale: 'it-IT' });

const variables = [
  'MELODICO_PUBLIC_URL',
  'MELODICO_OIDC__ISSUER_URL',
  'MELODICO_OIDC__CLIENT_ID',
  'MELODICO_OIDC__CLIENT_SECRET'
];

test.beforeEach(async ({ page }) => {
  await signIn(page);
});

test('monitoring shows local settings and counts without exposing credentials', async ({
  page
}) => {
  await page.goto('/settings/services');
  const section = page.getByRole('region', { name: 'Monitoraggio' });
  const oidc = section.getByRole('article', { name: 'Authentik (OIDC)' });
  await expect(oidc.getByText('Non configurato')).toBeVisible();
  await expect(oidc.getByText('4 variabili')).toBeVisible();
  await expect(section.getByText('Non configurato')).toHaveCount(7);
  await expect(section.getByRole('article', { name: 'Deezer' }).getByText('Attivo')).toBeVisible();
  await expect(section.getByRole('article', { name: 'Ollama' })).toContainText(
    '1 variabile (+3 facoltative)'
  );
  await expect(section.locator('input, textarea')).toHaveCount(0);
  await checkA11y(page);
});

test('the Open Library switch saves immediately from the keyboard', async ({ page }) => {
  let checks = 0;
  await page.route('**/api/admin/connections', (route) => {
    checks += 1;
    return route.fallback();
  });
  let saved: unknown;
  await page.route('**/api/admin/settings', async (route) => {
    if (route.request().method() !== 'PUT') return route.fallback();
    saved = route.request().postDataJSON();
    const current = await (await page.request.get('/api/admin/settings')).json();
    return route.fulfill({ json: { ...current, openlibrary: { enabled: false } } });
  });
  await page.goto('/settings/services');
  const monitor = page.getByRole('region', { name: 'Monitoraggio' });
  await expect(monitor.getByRole('article', { name: 'Authentik (OIDC)' })).toBeVisible();
  const card = monitor.getByRole('article', { name: 'Open Library' });
  await expect(card.getByText('Attivo')).toBeVisible();
  await expect(card).toContainText('Trama, anno e autori degli audiolibri.');
  await expect(card).toContainText('Nessuna chiave: si accende in Servizi, qui sotto.');
  await expect(card.getByRole('button')).toHaveCount(0);
  const section = page.getByRole('region', { name: 'Open Library' });
  const toggle = section.getByRole('switch', { name: 'Open Library attivo' });
  await expect(toggle).toHaveAccessibleDescription(/melodico non è affiliato a Open Library/);
  await expect(toggle).toHaveAttribute('aria-checked', 'true');
  await toggle.press('Space');
  await expect.poll(() => saved).toEqual({ openlibrary: { enabled: false } });
  await expect(page.getByText('Impostazioni salvate.')).toBeVisible();
  await expect(toggle).toHaveAttribute('aria-checked', 'false');
  await expect(card.getByText('Spento', { exact: true })).toBeVisible();
  await expect(card).toContainText('Spento: niente metadati per gli audiolibri.');
  await expect(monitor.getByRole('article', { name: 'Deezer' })).toContainText('Attivo');
  expect(checks).toBe(1);
  await checkA11y(page);
});

test('a check that works shows an active connection', async ({ page }) => {
  await page.route('**/api/admin/connections', (route) =>
    route.fulfill({ json: [{ name: 'oidc', variables, state: 'ok', message: null }] })
  );
  await page.goto('/settings/services');
  const section = page.getByRole('region', { name: 'Monitoraggio' });
  await expect(section.getByText('Tutto a posto: la connessione è riuscita.')).toBeVisible();
  await expect(section.getByText('MELODICO_OIDC__CLIENT_SECRET')).toHaveCount(0);
  await checkA11y(page);
});

test('a failed check shows an error with the message, and checks again on demand', async ({
  page
}) => {
  const message = 'cannot reach auth.example.org:443: connection refused';
  let asked = 0;
  await page.route('**/api/admin/connections', (route) => {
    asked += 1;
    return route.fulfill({ json: [{ name: 'oidc', variables, state: 'error', message }] });
  });
  await page.goto('/settings/services');
  const section = page.getByRole('region', { name: 'Monitoraggio' });
  await expect(page.getByRole('tab', { name: 'AI e servizi Da controllare' })).toBeVisible();
  await expect(section.getByText('Errore')).toBeVisible();
  await expect(section.getByText(message)).toBeVisible();
  await checkA11y(page);
  await expect.poll(() => asked).toBe(1);
  await section.getByRole('button', { name: 'Verifica di nuovo' }).click();
  await expect.poll(() => asked).toBe(2);
  await expect(section.getByText(message)).toBeVisible();
});

test('checking again keeps the list, the scroll and the focus in place', async ({ page }) => {
  let release = () => {};
  let asked = 0;
  await page.route('**/api/admin/connections', async (route) => {
    asked += 1;
    // The second check waits until the test has looked at the page.
    if (asked > 1) await new Promise<void>((done) => (release = done));
    await route.fulfill({ json: [{ name: 'oidc', variables, state: 'ok', message: null }] });
  });
  await page.goto('/settings/services');
  const section = page.getByRole('region', { name: 'Monitoraggio' });
  await expect(section.getByText('Tutto a posto: la connessione è riuscita.')).toBeVisible();
  const button = section.getByRole('button', { name: 'Verifica di nuovo' });
  await button.scrollIntoViewIfNeeded();
  const scrolled = await page.evaluate(() => scrollY);
  await button.focus();
  await page.keyboard.press('Enter');
  const busy = section.getByRole('button', { name: 'Verifica in corso…' });
  await expect(busy).toHaveAttribute('aria-disabled', 'true');
  await expect(section.getByText('Tutto a posto: la connessione è riuscita.')).toBeVisible();
  await expect(busy).toBeFocused();
  expect(await page.evaluate(() => scrollY)).toBe(scrolled);
  // A press while it checks asks nothing more.
  await page.keyboard.press('Enter');
  await expect.poll(() => asked).toBe(2);
  release();
  await expect(button).toBeFocused();
  expect(asked).toBe(2);
  expect(await page.evaluate(() => scrollY)).toBe(scrolled);
  await checkA11y(page);
});
