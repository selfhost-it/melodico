import { newUser } from './accounts';
import { checkA11y, expect, homeHeading, signIn, test } from './fixtures';
import { routes } from './routes';

// The routes of the app: each one opens from its address, has its title and passes axe.
// The albums of the edge library have no cover: the Tracks page gets 404 from GET /api/images/album/{id}.
test.use({ locale: 'it-IT', expectedErrors: [/status of 404/] });

test('every route opens from its address, with its title', async ({ page, browserName }) => {
  test.setTimeout(120_000);
  await signIn(page);
  for (const [path, title, heading] of routes) {
    // The users and the profile as users of their own: the sessions of the shared admin, hundreds by
    // now, fill its own card on both pages and slow down axe.
    if (path === '/settings') await newUser(page, `routes-admin-${browserName}`, 'admin');
    if (path === '/settings/preferences') {
      // Out of settings first: it loads the users again when anybody plays a track, with the session of a
      // user who is not an admin by then (403).
      await page.goto('about:blank');
      await newUser(page, `routes-${browserName}`);
    }
    await page.goto(path);
    const name = heading ?? title;
    await expect(page.getByRole('heading', { level: 1, name, exact: true })).toBeVisible();
    await expect(page).toHaveTitle(`${title} – melodico`);
    await checkA11y(page);
  }
});

test('a deep link survives a reload', async ({ page }) => {
  await signIn(page);
  await page.goto('/playlists/7/rules');
  await expect(
    page.getByRole('heading', { level: 1, name: 'Regole della playlist' })
  ).toBeVisible();
  await page.reload();
  await expect(
    page.getByRole('heading', { level: 1, name: 'Regole della playlist' })
  ).toBeVisible();
});

test.describe('without a session', () => {
  test('a page sends to the sign-in page, with a clean console', async ({ page }) => {
    // The server info says that there is no session: the app asks nothing that would get a 401.
    const asked: string[] = [];
    page.on('request', (request) => asked.push(new URL(request.url()).pathname));
    await page.goto('/artists');
    await expect(page).toHaveURL(/\/login\?next=%2Fartists$/);
    await expect(page.getByRole('heading', { level: 1, name: 'Accedi' })).toBeVisible();
    expect(asked).not.toContain('/api/auth/me');
    expect(asked).not.toContain('/api/me/prefs');
  });
});

test('the keyboard skips to the content, and a navigation focuses the page title', async ({
  page
}) => {
  await signIn(page);
  await page.goto('/');
  await expect(page.getByRole('heading', { level: 1, name: homeHeading })).toBeVisible();
  await page.keyboard.press('Tab');
  const skip = page.getByRole('link', { name: 'Vai al contenuto' });
  await expect(skip).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('main')).toBeFocused();
  await page
    .getByRole('navigation', { name: 'Navigazione principale' })
    .getByRole('link', { name: 'Artisti' })
    .click();
  await expect(page.getByRole('heading', { level: 1, name: 'Artisti' })).toBeFocused();
  await expect(page).toHaveTitle('Artisti – melodico');
});

test('old account links redirect into Settings and unknown sections fall back', async ({
  page
}) => {
  await newUser(page, 'routes-old', 'admin');
  for (const [old, path] of [
    ['/users', '/settings/users'],
    ['/profile', '/settings/preferences'],
    ['/settings/unknown', '/settings']
  ]) {
    await page.goto(old);
    await expect(page).toHaveURL(path);
    await expect(page.getByRole('heading', { level: 1, name: 'Impostazioni' })).toBeVisible();
  }
});
