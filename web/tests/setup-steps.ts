import type { Page } from '@playwright/test';
import { serverInfo, signIn } from './fixtures';

// The steps of the setup for its tests. The test server has its admin already, so the
// tests answer for a server waiting for it.

type Folder = { path: string; state: 'readable' | 'empty' | 'not_found' | 'unreadable' } | null;
export type Folders = { music_dir: Folder; audiobooks_dir: Folder };

export const musicOnly: Folders = {
  music_dir: { path: '/srv/media/musica', state: 'readable' },
  audiobooks_dir: null
};

/** A server waiting for its first admin, whose setup code is right and shows `folders`. */
export async function waiting(page: Page, folders: Folders = musicOnly) {
  await serverInfo(page, { needs_setup: true });
  await page.route('**/api/setup/check', (route) => route.fulfill({ json: folders }));
}

export const refusal = (status: number, code: string) => ({
  status,
  json: { error: { code, message: code } }
});

/** Step 1: the code, sent with Enter from the keyboard. */
export async function start(page: Page, code = 'ABCD-EFGH') {
  await page.goto('/setup');
  await page.getByLabel('Codice di setup').fill(code);
  await page.getByLabel('Codice di setup').press('Enter');
}

/** Steps 1 and 2, to the admin. */
export async function toAdmin(page: Page, code?: string) {
  await start(page, code);
  await page.getByRole('button', { name: 'Continua' }).click();
}

export async function fillAdmin(page: Page, email = '', password = 'notte-di-vinile') {
  await page.getByLabel('Nome utente').fill('giulia');
  await page.getByLabel('Indirizzo email (facoltativo)').fill(email);
  await page.getByLabel('Password', { exact: true }).fill(password);
  await page.getByLabel('Ripeti la password').fill(password);
}

/**
 * The server creates the admin and opens a session: the test admin stands for it. The server then no
 * longer waits for its setup, so /api/server/info answers as it is again.
 */
export async function creates(page: Page): Promise<() => unknown> {
  let sent: unknown;
  await page.route('**/api/setup', async (route) => {
    sent = route.request().postDataJSON();
    await signIn(page);
    await page.unroute('**/api/server/info');
    await route.fulfill({ json: {} });
  });
  return () => sent;
}

/** Picks English in the field of the language of the setup. */
export async function english(page: Page) {
  await page.getByRole('combobox', { name: /Lingua/ }).click();
  // The menu slides in. Clicked while it moves, Playwright scrolls the page between retries,
  // the menu flips below the field, and the click lands outside it: wait for the slide to end.
  await page
    .getByRole('listbox')
    .evaluate((menu) => Promise.all(menu.getAnimations().map((a) => a.finished)));
  await page.getByRole('option', { name: 'English' }).click();
}

export const create = (page: Page) => page.getByRole('button', { name: 'Crea l’account' }).click();
