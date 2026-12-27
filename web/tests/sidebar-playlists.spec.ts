import { listener, newUser } from './accounts';
import { checkA11y, expect, signIn, test } from './fixtures';

// The sidebar of the shell, in Italian.
test.use({ locale: 'it-IT' });

test.beforeEach(async ({ page }) => {
  await signIn(page);
});

const sidebar = (page: import('@playwright/test').Page) =>
  page.getByRole('navigation', { name: 'Navigazione principale' });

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
  await expect(sidebar(page).getByRole('link', { name: /Le tue playlist/i })).toHaveAttribute(
    'aria-current',
    'page'
  );
});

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
test.describe('the playlists of the sidebar', () => {
  test.use({ expectedErrors: [/404/] });

  test('the heading stays inactive while loading and for a missing playlist', async ({ page }) => {
    let release!: () => void;
    const held = new Promise<void>((resolve) => {
      release = resolve;
    });
    await page.route('**/api/playlists', async (route) => {
      await held;
      await route.fulfill({ json: [playlist(7, 'Notturni', 'manual')] });
    });
    await page.route('**/api/playlists/999*', (route) => route.fulfill({ status: 404 }));
    await page.goto('/playlists/999');
    const nav = sidebar(page);
    const heading = nav.getByRole('link', { name: /Le tue playlist/i });
    await expect(heading).toBeVisible();
    await expect(heading).not.toHaveAttribute('aria-current');
    release();
    await expect(nav.getByRole('link', { name: 'Notturni' })).toBeVisible();
    await expect(nav.locator('[aria-current]')).toHaveCount(0);
    await checkA11y(page);
  });

  test('the sidebar lists the playlists, smart ones with their badge', async ({ page }) => {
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
    await expect(smart).toHaveCSS('height', '44px');
    await expect(smart.locator('.cover')).toHaveCSS('width', '28px');
    await expect(smart.locator('.cover')).toHaveCSS('height', '28px');
    await expect(nav.getByRole('link', { name: /Le tue playlist/i })).not.toHaveAttribute(
      'aria-current'
    );
    await expect(smart).toHaveAttribute('aria-current', 'page');
    await checkA11y(page);
  });
});

test('the heading opens all playlists even when there are none', async ({ page }) => {
  await page.route('**/api/playlists', (route) => route.fulfill({ json: [] }));
  await page.goto('/albums');
  const nav = sidebar(page);
  const heading = nav.getByRole('link', { name: /Le tue playlist/i });
  await expect(heading).toHaveAttribute('href', '/playlists');
  await heading.click();
  await expect(heading).toHaveAttribute('aria-current', 'page');
  await expect(nav.getByRole('button', { name: 'Nuova playlist' })).toBeEnabled();
  await checkA11y(page);
});

test('only the rows scroll and a long name leaves room for SMART', async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 800 });
  const name = 'Musica per una lunga domenica di primavera';
  const playlists = Array.from({ length: 40 }, (_, i) =>
    playlist(i + 1, i ? 'Mix ' + i : name, i ? 'manual' : 'smart')
  );
  await page.route('**/api/playlists', (route) => route.fulfill({ json: playlists }));
  await page.goto('/albums');
  const nav = sidebar(page);
  const smart = nav.getByRole('link', { name: /Musica per una/ });
  const badge = smart.getByText('SMART');
  await expect(badge).toBeVisible();
  const box = (await badge.boundingBox())!;
  expect(box.x + box.width).toBeLessThan(232);
  const rows = nav.locator('.rows');
  expect(await rows.evaluate((el) => el.scrollHeight > el.clientHeight)).toBe(true);
  await rows.evaluate((el) => (el.scrollTop = el.scrollHeight));
  await expect(nav.getByRole('link', { name: 'Mix 39' })).toBeInViewport();
  await expect(nav.getByRole('link', { name: 'Home', exact: true })).toBeInViewport({ ratio: 1 });
  await expect(nav.getByRole('button', { name: /Amministratore/ })).toBeInViewport({ ratio: 1 });
  await checkA11y(page);
});

test('collapsed playlists have only a cover and an accessible name', async ({ page }) => {
  await page.route('**/api/me/prefs', async (route) => {
    if (route.request().method() === 'PUT')
      return route.fulfill({ json: route.request().postDataJSON() });
    const response = await route.fetch();
    await route.fulfill({ response, json: { ...(await response.json()), nav_collapsed: true } });
  });
  await page.route('**/api/playlists', (route) =>
    route.fulfill({ json: [playlist(8, 'Mai ascoltati', 'smart')] })
  );
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto('/albums');
  const nav = sidebar(page);
  await expect(nav).toHaveCSS('width', '76px');
  const smart = nav.getByRole('link', { name: 'Mai ascoltati' });
  await expect(smart).toHaveAttribute('title', 'Mai ascoltati');
  await expect(smart.locator('.cover')).toHaveCSS('width', '28px');
  await expect(nav.getByText('SMART')).toHaveCount(0);

  // Exercise the resize with a populated grid, even when the preference loaded first.
  const row = page.getByRole('list', { name: 'Album' }).locator('.row').first();
  const columns = () => row.getByRole('listitem').count();
  await expect.poll(columns).toBeGreaterThan(3);
  const wide = await columns();
  await nav.getByRole('button', { name: 'Espandi il menu' }).click();
  await expect(nav).toHaveCSS('width', '232px');
  await page.setViewportSize({ width: 960, height: 900 });
  await expect.poll(columns).toBeLessThan(wide);
  await nav.getByRole('button', { name: 'Riduci il menu' }).click();
  await expect(nav).toHaveCSS('width', '76px');
  await expect(smart).toHaveAttribute('title', 'Mai ascoltati');
  await checkA11y(page);
});

test('starting the last playlist moves it to the top, even after reloading', async ({
  page,
  browserName
}) => {
  const [track] = await listener(page, 'sidebar-plays', browserName);
  const headers = { 'sec-fetch-site': 'same-origin' };
  const names = ['Morning', 'Noon', 'Evening'];
  const ids = [];
  for (const name of names) {
    const made = await page.request.post('/api/playlists', { headers, data: { name } });
    expect(made.status()).toBe(201);
    const { id } = await made.json();
    ids.push(id);
    const added = await page.request.post('/api/playlists/' + id + '/tracks', {
      headers,
      data: { tracks: [track] }
    });
    expect(added.status()).toBe(204);
  }
  await page.goto('/playlists/' + ids[0]);
  const rows = sidebar(page).getByRole('link', { name: /^(Morning|Noon|Evening)$/ });
  await expect(rows).toHaveText(['Evening', 'Noon', 'Morning']);
  await page.getByRole('main').getByRole('button', { name: 'Riproduci', exact: true }).click();
  await expect(rows).toHaveText(['Morning', 'Evening', 'Noon']);
  await page.reload();
  await expect(rows).toHaveText(['Morning', 'Evening', 'Noon']);
  await checkA11y(page);
});

test('clearing history restores the default playlist order without a reload', async ({ page }) => {
  await newUser(page, 'sidebar-clear');
  const headers = { 'sec-fetch-site': 'same-origin' };
  const create = async (name: string) => {
    const made = await page.request.post('/api/playlists', { headers, data: { name } });
    expect(made.status()).toBe(201);
    return (await made.json()).id;
  };
  const first = await create('Earlier');
  await create('Later');
  const played = await page.request.post('/api/playlists/' + first + '/played', { headers });
  expect(played.status()).toBe(204);

  await page.goto('/settings/preferences');
  const rows = sidebar(page).getByRole('link', { name: /^(Earlier|Later)$/ });
  await expect(rows).toHaveText(['Earlier', 'Later']);
  await page.getByRole('button', { name: 'Cancella la cronologia…' }).click();
  await page.getByRole('alertdialog').getByRole('button', { name: 'Cancella' }).click();
  await expect(rows).toHaveText(['Later', 'Earlier']);
  await checkA11y(page);
});
