import { checkA11y, expect, homeHeading, signIn, test } from './fixtures';

// The sidebar of the shell, in Italian.
test.use({ locale: 'it-IT' });

test.beforeEach(async ({ page }) => {
  await signIn(page);
});

const sidebar = (page: import('@playwright/test').Page) =>
  page.getByRole('navigation', { name: 'Navigazione principale' });

test('the sidebar links the sections and marks the current one', async ({ page }) => {
  await page.goto('/albums');
  const nav = sidebar(page);
  for (const name of ['Home', 'Radio', 'Album', 'Artisti', 'Brani', 'Cartelle', 'Impostazioni']) {
    await expect(nav.getByRole('link', { name, exact: true })).toBeVisible();
  }
  await expect(nav.getByRole('link', { name: 'Album', exact: true })).toHaveAttribute(
    'aria-current',
    'page'
  );
  // Audiobooks have no pages yet.
  await expect(nav.getByRole('link', { name: 'Audiolibri' })).toHaveCount(0);
  await expect(nav.getByRole('button', { name: 'Nuova playlist' })).toBeEnabled();
  await expect(nav.getByRole('link', { name: 'Playlist', exact: true })).toHaveAttribute(
    'href',
    '/playlists'
  );
  await expect(nav.getByText('Server online')).toBeVisible();
  await checkA11y(page);
});

test('the + of the playlists opens a menu to create a playlist or a smart one', async ({
  page
}) => {
  await page.goto('/albums');
  const add = sidebar(page).getByRole('button', { name: 'Nuova playlist' });
  await expect(add).toHaveAttribute('title', 'Nuova playlist');
  // From the keyboard: Enter opens the menu, the arrows move, Escape closes it.
  await add.focus();
  await page.keyboard.press('Enter');
  const menu = page.getByRole('menu');
  await expect(menu.getByRole('menuitem')).toHaveText([
    /Crea una playlist\s*Scegli tu i brani/,
    /Crea una playlist smart\s*Si riempie/
  ]);
  await expect(add).toHaveAttribute('data-state', 'open');
  await checkA11y(page);
  await page.keyboard.press('Escape');
  await expect(menu).toBeHidden();

  await add.focus();
  await page.keyboard.press('Enter');
  await expect(menu.getByRole('menuitem').first()).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/\/playlists\/new-smart$/);
  await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
});

test('the logo is melodico, 32 px high, in each of the four accents', async ({ page }) => {
  await page.goto('/');
  const logo = sidebar(page).getByRole('link', { name: 'melodico', exact: true });
  const mark = logo.locator('svg');
  // Logo B with the name.
  await expect(mark).toHaveAttribute('viewBox', '-4 -4 319.59 72');
  await expect(mark).toHaveCSS('height', '32px');
  // The shell sets the accent of the preferences first; then each accent repaints the logo.
  await expect(page.locator('html')).toHaveAttribute('data-accent', /.+/);
  const accents = {
    lime: 'rgb(198, 244, 50)',
    orange: 'rgb(255, 106, 61)',
    periwinkle: 'rgb(140, 155, 255)',
    teal: 'rgb(47, 211, 198)'
  };
  for (const [accent, rgb] of Object.entries(accents)) {
    await page.evaluate((a) => (document.documentElement.dataset.accent = a), accent);
    await expect(mark).toHaveCSS('color', rgb);
  }
});

test.describe('the playlists of the sidebar', () => {
  // Only the list is mocked: the page of playlist 8 is not found.
  test.use({ expectedErrors: [/404/] });

  test('the sidebar lists the playlists, smart ones with their badge', async ({ page }) => {
    const playlist = (id: number, name: string, kind: string) => ({
      id,
      name,
      kind,
      description: '',
      cover_kind: 'collage',
      created_at: 0,
      updated_at: 0,
      duration_ms: 0,
      mine: true,
      owner: 'e2e',
      owner_id: 1,
      shared: false,
      track_count: 0
    });
    await page.route('**/api/playlists', (route) =>
      route.fulfill({
        json: [playlist(7, 'Notturni', 'manual'), playlist(8, 'Mai ascoltati', 'smart')]
      })
    );
    await page.goto('/playlists/8');
    const nav = sidebar(page);
    await expect(nav.getByRole('link', { name: 'Notturni' })).toHaveAttribute(
      'href',
      '/playlists/7'
    );
    const smart = nav.getByRole('link', { name: /Mai ascoltati/ });
    await expect(smart).toContainText('SMART');
    await expect(smart).toHaveAttribute('aria-current', 'page');
    await checkA11y(page);
  });
});

test.describe('the scan widget', () => {
  // A stream that ends is opened again; Firefox reports the end.
  test.use({ expectedErrors: [/api\/events/] });

  test('follows the progress events of a scan', async ({ page }) => {
    const progress = { id: 99, kind: 'scan', percent: 42, counters: { albums_added: 3 } };
    await page.route('**/api/events', (route) =>
      route.fulfill({
        status: 200,
        contentType: 'text/event-stream',
        body: `event: job.progress\ndata: ${JSON.stringify(progress)}\n\n`
      })
    );
    await page.goto('/');
    const nav = sidebar(page);
    await expect(nav.getByText('Scansione in corso')).toBeVisible();
    await expect(nav.getByText('42%')).toBeVisible();
    await expect(nav.getByText('3 nuovi album trovati')).toBeVisible();
    await expect(
      nav.getByRole('progressbar', { name: 'Avanzamento della scansione' })
    ).toHaveAttribute('aria-valuenow', '42');
    await expect(nav.getByRole('button', { name: 'Interrompi' })).toBeVisible();
    await checkA11y(page);
  });
});

test.describe('the scan button', () => {
  // Another browser may be scanning: the server answers 409, and the widget shows that scan.
  test.use({ expectedErrors: [/status of 409/] });

  test('starts a scan, and the widget tells when it ended', async ({ page }) => {
    await page.goto('/');
    const nav = sidebar(page);
    const scan = nav.getByRole('button', { name: 'Scansiona la libreria ora' });
    await expect(scan).toBeVisible({ timeout: 30_000 });
    await scan.click();
    // "ieri" when the scan ends just before midnight and the widget shows it just after.
    await expect(nav.getByText(/^Ultima scansione: (oggi|ieri), \d\d:\d\d$/)).toBeVisible({
      timeout: 30_000
    });
  });
});

test('the menu collapses to its icons, and the choice stays in the preferences', async ({
  page
}) => {
  // The preferences of this test only: the other tests share the user.
  let saved: Record<string, unknown> | undefined;
  await page.route('**/api/me/prefs', async (route) => {
    if (route.request().method() === 'PUT') {
      saved = route.request().postDataJSON();
      return route.fulfill({ json: saved });
    }
    const answer = await route.fetch();
    return route.fulfill({ response: answer, json: saved ?? (await answer.json()) });
  });
  await page.goto('/');
  const nav = sidebar(page);
  await expect(nav).toHaveCSS('width', '232px');
  await nav.getByRole('button', { name: 'Riduci il menu' }).click();
  await expect(nav).toHaveCSS('width', '76px');
  // PUT replaces every preference: the others go along unchanged.
  await expect.poll(() => saved).toMatchObject({ nav_collapsed: true, language: 'auto' });
  await page.reload();
  const expand = nav.getByRole('button', { name: 'Espandi il menu' });
  await expect(expand).toHaveAttribute('aria-expanded', 'false');
  await expect(nav).toHaveCSS('width', '76px');
  // Only the icons show, and the symbol of the logo; the links keep their names.
  await expect(nav.getByRole('link', { name: 'Brani' })).toBeVisible();
  await expect(
    nav.getByRole('link', { name: 'melodico', exact: true }).locator('svg')
  ).toHaveAttribute('viewBox', '0 0 64 64');
  await checkA11y(page);
  await expand.click();
  await expect(nav).toHaveCSS('width', '232px');
  await expect.poll(() => saved?.nav_collapsed).toBe(false);
});

test('the menu keeps the preferences another device changed meanwhile', async ({ page }) => {
  let saved: Record<string, unknown> | undefined;
  let reads = 0;
  await page.route('**/api/me/prefs', async (route) => {
    if (route.request().method() === 'PUT') {
      saved = route.request().postDataJSON();
      return route.fulfill({ json: saved });
    }
    const answer = await route.fetch();
    const prefs = await answer.json();
    // The first read is the page's; by the next one the phone has chosen teal and English.
    reads += 1;
    const json = reads === 1 ? prefs : { ...prefs, accent: '#2FD3C6', language: 'en' };
    return route.fulfill({ response: answer, json });
  });
  await page.goto('/');
  await sidebar(page).getByRole('button', { name: 'Riduci il menu' }).click();
  await expect
    .poll(() => saved)
    .toMatchObject({ nav_collapsed: true, accent: '#2FD3C6', language: 'en' });
});

test.describe('on a narrow screen', () => {
  // The drawer opens the Tracks page, whose albums have no cover in the edge library: 404.
  test.use({ viewport: { width: 600, height: 900 }, expectedErrors: [/status of 404/] });

  test('the menu is a drawer', async ({ page }) => {
    await page.goto('/');
    await expect(page.getByRole('heading', { level: 1, name: homeHeading })).toBeVisible();
    await expect(sidebar(page)).toBeHidden();
    const open = page.getByRole('button', { name: 'Apri il menu' });
    await open.click();
    const drawer = page.getByRole('dialog', { name: 'Navigazione principale' });
    await expect(drawer).toBeVisible();
    await checkA11y(page);
    await page.keyboard.press('Escape');
    await expect(drawer).toBeHidden();
    await open.click();
    await drawer.getByRole('link', { name: 'Brani' }).click();
    await expect(page).toHaveURL(/\/tracks$/);
    await expect(drawer).toBeHidden();
  });
});
