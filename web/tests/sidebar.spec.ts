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
  for (const name of ['Home', 'Radio', 'Album', 'Artisti', 'Brani', 'Libri', 'Autori']) {
    await expect(nav.getByRole('link', { name, exact: true })).toBeVisible();
  }
  for (const name of ['Musica', 'Audiolibri']) {
    const group = nav.getByRole('button', { name });
    await expect(group).toHaveAttribute('aria-expanded', 'true');
    await expect(group).toHaveCSS('height', '40px');
  }
  await expect(nav.getByText(/^(Cartelle|Libreria)$/)).toHaveCount(0);
  const album = nav.getByRole('link', { name: 'Album', exact: true });
  await expect(album).toHaveAttribute('aria-current', 'page');
  await expect(album).toHaveCSS('height', '36px');
  await expect(album.locator('svg')).toHaveCSS('width', '16px');
  await expect(nav.getByRole('button', { name: 'Musica' })).toHaveCSS('font-weight', '600');
  await checkA11y(page);
});

test('groups remember their state and open on navigation with reduced motion', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.goto('/');
  const nav = sidebar(page);
  const books = nav.getByRole('button', { name: 'Audiolibri' });
  await books.press('Space');
  await expect(books).toHaveAttribute('aria-expanded', 'false');
  const list = page.locator('#' + (await books.getAttribute('aria-controls')));
  await expect(list).toHaveCSS('transition-duration', '0s');
  await expect(nav).toHaveCSS('transition-duration', '0s');
  await expect(list).toHaveCSS('height', '0px');
  await expect(nav.getByRole('link', { name: 'Libri' })).toBeHidden();
  await page.keyboard.press('Tab');
  await expect(nav.locator('a[href="/playlists"]')).toBeFocused();
  await checkA11y(page);
  await page.reload();
  await expect(books).toHaveAttribute('aria-expanded', 'false');
  await page.goto('/audiobooks');
  await expect(books).toHaveAttribute('aria-expanded', 'true');
  await expect(nav.getByRole('link', { name: 'Libri' })).toHaveAttribute('aria-current', 'page');
  await books.press('Enter');
  await expect(books).toHaveAttribute('aria-expanded', 'false');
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

test('the admin menu follows scan progress and returns focus on Escape', async ({ page }) => {
  // Keep the stream open and isolate it from scans started by other tests.
  await page.addInitScript(() => {
    window.EventSource = class extends EventTarget {
      onopen?: () => void;

      constructor() {
        super();
        queueMicrotask(() => {
          this.onopen?.();
          const data = JSON.stringify({ id: 99, kind: 'scan', percent: 42 });
          this.dispatchEvent(new MessageEvent('job.progress', { data }));
        });
      }

      close() {}
    } as unknown as typeof EventSource;
  });
  await page.goto('/');
  const nav = sidebar(page);
  const admin = nav.getByRole('button', { name: /Amministratore/ });
  await admin.press('Enter');
  const menu = page.getByRole('menu');
  const status = 'Server online · scansione in corso, 42%';
  await expect(menu.getByText(status)).toBeVisible();
  await expect(menu).toHaveAccessibleDescription(status);
  await expect(nav.getByText(/Server online/)).toHaveCount(0);
  await checkA11y(page);
  await page.keyboard.press('Escape');
  await expect(menu).toBeHidden();
  await expect(admin).toBeFocused();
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
  await expect.poll(async () => (await page.getByRole('main').boundingBox())?.x).toBe(76);
  await expect(nav.getByRole('link', { name: 'Brani' })).toHaveCount(0);
  const music = nav.getByRole('button', { name: 'Musica' });
  await expect(music).toHaveAttribute('title', 'Musica');
  await expect(
    nav.getByRole('link', { name: 'melodico', exact: true }).locator('svg')
  ).toHaveAttribute('viewBox', '0 0 64 64');
  await checkA11y(page);
  await music.press('Enter');
  const menu = page.getByRole('menu', { name: 'Musica' });
  await expect(menu.getByRole('menuitem')).toHaveText(['Album', 'Artisti', 'Brani']);
  await expect(menu.getByRole('menuitem').first()).toBeFocused();
  await checkA11y(page);
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/\/artists$/);
  await expect(menu).toBeHidden();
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

for (const viewport of [
  { width: 375, height: 600 },
  { width: 1366, height: 650 }
]) {
  test(`the scrolled panel covers the user button at ${viewport.height}px high`, async ({
    page
  }) => {
    await page.setViewportSize(viewport);
    await page.goto('/albums');
    if (viewport.width === 375) await page.getByRole('button', { name: 'Apri il menu' }).click();
    const nav = sidebar(page);
    const user = nav.getByRole('button', { name: /Amministratore/ });
    await user.scrollIntoViewIfNeeded();
    await expect(user).toBeInViewport({ ratio: 1 });
    await expect(nav).toHaveCSS('background-color', 'rgb(14, 14, 19)');
    await expect(nav).toHaveCSS('border-right-width', '1px');
    const panel = (await nav.boundingBox())!;
    const button = (await user.boundingBox())!;
    expect(panel.y + panel.height).toBeGreaterThanOrEqual(button.y + button.height);
    await checkA11y(page);
  });
}

test.describe('on a narrow screen', () => {
  // The drawer opens the Tracks page, whose albums have no cover in the edge library: 404.
  test.use({ viewport: { width: 600, height: 900 }, expectedErrors: [/status of 404/] });

  test('reopening the drawer keeps the current group closed until navigation', async ({ page }) => {
    await page.goto('/albums');
    const open = page.getByRole('button', { name: 'Apri il menu' });
    const drawer = page.getByRole('dialog', { name: 'Navigazione principale' });
    const music = drawer.getByRole('button', { name: 'Musica' });
    await open.click();
    await music.click();
    await expect(music).toHaveAttribute('aria-expanded', 'false');
    await page.keyboard.press('Escape');
    await expect(drawer).toBeHidden();
    await open.click();
    await expect(music).toHaveAttribute('aria-expanded', 'false');
    await checkA11y(page);
    await drawer.getByRole('link', { name: 'Home', exact: true }).click();
    await expect(drawer).toBeHidden();
    await page.goBack();
    await expect(page).toHaveURL(/\/albums$/);
    await open.click();
    await expect(music).toHaveAttribute('aria-expanded', 'true');
  });

  test('the menu is a drawer', async ({ page }) => {
    await page.goto('/');
    await expect(page.getByRole('heading', { level: 1, name: homeHeading })).toBeVisible();
    await expect(sidebar(page)).toBeHidden();
    const open = page.getByRole('button', { name: 'Apri il menu' });
    await open.click();
    const drawer = page.getByRole('dialog', { name: 'Navigazione principale' });
    await expect(drawer).toBeVisible();
    await drawer.getByRole('button', { name: 'Audiolibri' }).click();
    await expect(drawer.getByRole('link', { name: 'Libri' })).toBeHidden();
    await checkA11y(page);
    await page.keyboard.press('Escape');
    await expect(drawer).toBeHidden();
    await open.click();
    await expect(drawer.getByRole('button', { name: 'Audiolibri' })).toHaveAttribute(
      'aria-expanded',
      'false'
    );
    await drawer.getByRole('link', { name: 'Brani' }).click();
    await expect(page).toHaveURL(/\/tracks$/);
    await expect(drawer).toBeHidden();
  });
});
