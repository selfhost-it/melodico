import { checkA11y, expect, homeHeading, signIn, test } from './fixtures';

// The global banners of the shell.
test.use({ locale: 'it-IT' });

test.beforeEach(async ({ page }) => {
  await signIn(page);
});

test('plain HTTP shows that the connection is not secure', async ({ page }) => {
  // The test server runs on http, so secure_context is already false; the route makes it explicit.
  await page.route('**/api/server/info', (route) =>
    route.fulfill({ json: { secure_context: false, oidc: false, transcoding: true } })
  );
  await page.goto('/');
  await expect(page.getByText('Connessione non protetta', { exact: false })).toBeVisible();
  await checkA11y(page);
});

test('a secure context shows no banner', async ({ page }) => {
  await page.route('**/api/server/info', (route) =>
    route.fulfill({ json: { secure_context: true, oidc: false, transcoding: true } })
  );
  await page.goto('/');
  await expect(page.getByRole('heading', { level: 1, name: homeHeading })).toBeVisible();
  await expect(page.getByText('Connessione non protetta', { exact: false })).toHaveCount(0);
});

test.describe('a server that does not answer', () => {
  // The browser reports the stream it cannot open.
  test.use({ expectedErrors: [/api\/events|ERR_|net::|NS_ERROR|failed|Failed/] });

  test('shows the offline banner after a while, and the light turns off', async ({ page }) => {
    await page.clock.install();
    await page.route('**/api/events', (route) => route.abort());
    await page.goto('/');
    await expect(page.getByRole('heading', { level: 1, name: homeHeading })).toBeVisible();
    const nav = page.getByRole('navigation', { name: 'Navigazione principale' });
    await nav.getByRole('button', { name: /Amministratore/ }).click();
    await expect(page.getByRole('menu').getByText('Server non raggiungibile')).toBeVisible();
    await page.keyboard.press('Escape');
    const banner = page.getByText('riprovo a collegarmi', { exact: false });
    await expect(banner).toHaveCount(0);
    await page.clock.runFor(11_000);
    await expect(banner).toBeVisible();
    await checkA11y(page);
  });
});

test('a scan that stops on an empty folder warns the admin', async ({ page }) => {
  await page.route('**/api/events', (route) =>
    route.fulfill({
      status: 200,
      contentType: 'text/event-stream',
      body: 'event: library.unmounted\ndata: {}\n\n'
    })
  );
  await page.goto('/');
  await expect(page.getByText('La cartella della musica sembra vuota o non montata')).toBeVisible();
});

test('the warning stays after a reload, from the last scan', async ({ page }) => {
  const error =
    'the music folder seems empty or not mounted (the folder is missing or cannot be read; 0 of 12 tracks missing)';
  const last = {
    id: 5,
    partial: false,
    state: 'failed',
    percent: 0,
    counters: {},
    error,
    finished_at: Math.floor(Date.now() / 1000)
  };
  await page.route('**/api/library/scan', (route) => route.fulfill({ json: { last } }));
  await page.goto('/');
  await expect(page.getByText('Controlla il mount, poi scegli Scansiona ora.')).toBeVisible();
  // The admin menu and the settings tell the refused scan from one that ended well.
  const nav = page.getByRole('navigation', { name: 'Navigazione principale' });
  await nav.getByRole('button', { name: /Amministratore/ }).click();
  await expect(
    page.getByRole('menu').getByText(/scansione fermata per proteggere la libreria/)
  ).toBeVisible();
  await page.keyboard.press('Escape');
  await checkA11y(page);
  await page.goto('/settings/library');
  const library = page.getByRole('region', { name: 'Salute della libreria', exact: true });
  await expect(library.getByText(/^Ultima scansione completa fermata/)).toBeVisible();

  // "Scansiona ora" of the banner starts a scan.
  const started = page.waitForRequest(
    (r) => r.url().endsWith('/api/library/scan') && r.method() === 'POST'
  );
  await page.getByRole('button', { name: 'Scansiona ora' }).first().click();
  await started;
});
