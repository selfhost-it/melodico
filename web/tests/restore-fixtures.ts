import type { Page } from '@playwright/test';
import { expect, signIn } from './fixtures';

export const file = 'melodico-20261218-0400.db';
export const verification = '**/api/server/info?restore_job_id=48';
export const backups = { latest: { file, at: 1797566400 }, count: 7 };
export const open = (page: Page) => page.getByRole('button', { name: 'Ripristina…' });
export const confirm = (page: Page) => page.getByRole('button', { name: 'Ripristina ora' });
export const progress = (page: Page) =>
  page.getByRole('progressbar', { name: 'Avanzamento del ripristino' });
export const savedJob = (page: Page) =>
  page.evaluate(() => JSON.parse(sessionStorage.getItem('melodico.restore') ?? 'null'));

export async function openServerSettings(page: Page) {
  const nav = page.getByRole('navigation', { name: 'Navigazione principale' });
  await nav.getByRole('button', { name: /Amministratore/ }).click();
  await page.getByRole('menuitem', { name: 'Impostazioni del server' }).click();
  await expect(page).toHaveURL('/settings/library');
  await page.getByRole('tab', { name: 'Configurazione' }).click();
}

export async function visit(page: Page, empty = false) {
  await signIn(page);
  await page.route('**/api/server/info*', async (route) => {
    const response = await route.fetch();
    const json = await response.json();
    if (json.admin) json.admin.backups = empty ? { latest: null, count: 0 } : backups;
    await route.fulfill({ response, json });
  });
  // The shared process must never actually restart during browser tests.
  await page.route('**/api/admin/restore', async (route) => {
    expect(route.request().method()).toBe('POST');
    expect(route.request().postDataJSON()).toEqual({ file });
    await route.fulfill({ status: 202, json: { job_id: 48 } });
  });
  await page.goto('/settings/configuration');
  await expect(open(page)).toBeVisible({ timeout: 15_000 });
}

// Drive the real stream's callbacks without interrupting other tests on this server.
export async function simulateEvents(page: Page) {
  await page.addInitScript(() => {
    window.EventSource = class extends EventSource {
      constructor(url: string | URL, options?: EventSourceInit) {
        super(url, options);
        window.addEventListener('restart', () => this.dispatchEvent(new Event('error')), {
          once: true
        });
        window.addEventListener('fail-restore', () =>
          this.dispatchEvent(
            new MessageEvent('job.finished', {
              data: JSON.stringify({ id: 48, kind: 'restore', state: 'failed' })
            })
          )
        );
      }
    };
  });
  await visit(page);
  await expect(page.locator('main').getByText('Server online', { exact: true })).toBeVisible();
  await open(page).click();
  const accepted = page.waitForResponse('**/api/admin/restore');
  const firstCheck = page.waitForResponse(verification);
  await confirm(page).click();
  await accepted;
  await (await firstCheck).finished();
  await expect(progress(page)).toBeVisible();
}
