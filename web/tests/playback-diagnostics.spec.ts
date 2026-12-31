import { readFile } from 'node:fs/promises';
import type { Page } from '@playwright/test';
import { listener, newUser, password, saveQueue } from './accounts';
import { checkA11y, expect, test } from './fixtures';

async function open(page: Page, name: string) {
  await page.locator('.user-button').press('Enter');
  await page.getByRole('menuitem', { name }).press('Enter');
  const dialog = page.getByRole('dialog', { name });
  await expect(dialog).toBeVisible();
  return dialog;
}

for (const [locale, role] of [
  ['it-IT', 'admin'],
  ['en-US', 'user']
] as const) {
  test.describe(locale, () => {
    test.use({ locale });
    test('runs only on request and expires after sleep for ' + role, async ({ page }) => {
      const it = locale === 'it-IT';
      const title = it ? 'Diagnostica riproduzione' : 'Playback diagnostics';
      await newUser(page, 'diagnostics', role);
      await page.goto('/albums');
      const dialog = await open(page, title);
      await checkA11y(page);
      if (process.env.E2E_DIAGNOSTICS_SHOTS && test.info().project.name === 'chromium') {
        await page.screenshot({ path: process.env.E2E_DIAGNOSTICS_SHOTS + '/' + locale + '.png' });
      }
      await dialog.getByRole('button', { name: it ? 'Annulla' : 'Cancel' }).press('Enter');
      await expect(dialog).toBeHidden();
      await expect(page.locator('.diagnostics-status')).toHaveCount(0);
      await open(page, title);
      await dialog
        .getByRole('button', { name: it ? 'Avvia diagnostica' : 'Start diagnostics' })
        .press('Enter');
      await expect(dialog).toBeHidden();
      const status = page.locator('.diagnostics-status');
      await expect(status).toHaveAccessibleName(it ? 'Diagnostica attiva' : 'Diagnostics active');
      await checkA11y(page);
      await page.clock.setFixedTime(new Date(Date.now() + 31 * 60 * 1000));
      await expect(status).toHaveAccessibleName(it ? 'Rapporto pronto' : 'Report ready');
      await status.press('Enter');
      await expect(dialog).toBeVisible();
      await checkA11y(page);
      await expect(
        dialog.getByRole('button', { name: it ? 'Scarica rapporto' : 'Download report' })
      ).toBeVisible();
      await expect(
        dialog.getByRole('button', { name: it ? 'Scarta rapporto' : 'Discard report' })
      ).toBeVisible();
      await expect(dialog.getByTestId('playback-report')).toContainText('"duration_seconds": 1800');
      await page.keyboard.press('Escape');
      await expect(dialog).toBeHidden();
      await page.reload();
      await expect(page.locator('.user-button')).toBeVisible();
      await expect(status).toHaveCount(0);
    });
  });
}

test.describe('signed-in page', () => {
  test.use({ locale: 'en-US' });
  test('discards active diagnostics on sign-out before another listener signs in', async ({
    page
  }) => {
    const other = await newUser(page, 'other-device');
    await newUser(page, 'first-device', 'listener');
    await page.goto('/albums');
    const dialog = await open(page, 'Playback diagnostics');
    await dialog.getByRole('button', { name: 'Start diagnostics' }).click();
    await expect(page.locator('.diagnostics-status')).toBeVisible();
    await page.locator('.user-button').click();
    await page.getByRole('menuitem', { name: 'Sign out' }).click();
    await expect(page).toHaveURL(/\/login/);
    await page.getByLabel('Username').fill(other);
    await page.getByLabel('Password', { exact: true }).fill(password);
    await page.getByRole('button', { name: 'Sign in', exact: true }).click();
    await open(page, 'Playback diagnostics');
    await expect(dialog.getByRole('button', { name: 'Start diagnostics' })).toBeVisible();
  });
});

test('keeps the preview local and downloads exactly that JSON only on request', async ({
  page
}) => {
  const username = await newUser(page, 'private-sentinel');
  await page.goto('/albums');
  const dialog = await open(page, 'Playback diagnostics');
  await checkA11y(page);
  const sent: string[] = [];
  const files: string[] = [];
  page.on('download', (file) => files.push(file.suggestedFilename()));
  page.on('request', (request) => {
    if (request.url().startsWith('http') && !['image', 'font'].includes(request.resourceType()))
      sent.push(request.method() + ' ' + new URL(request.url()).pathname);
  });
  const storage = () => page.evaluate(() => JSON.stringify([localStorage, sessionStorage]));
  const before = await storage();
  await dialog.getByRole('button', { name: 'Start diagnostics' }).click();
  await page.getByRole('button', { name: 'Diagnostics active' }).click();
  await dialog.getByRole('button', { name: 'Stop diagnostics' }).click();
  const preview = dialog.getByTestId('playback-report');
  const text = await preview.textContent();
  expect(text).not.toContain(username);
  expect(JSON.parse(text!).coverage.timeline_only).toBe(true);
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: 'Report ready' }).click();
  await expect(preview).toHaveText(text!);
  expect(files).toEqual([]);
  const pending = page.waitForEvent('download');
  await dialog.getByRole('button', { name: 'Download report' }).click();
  const file = await pending;
  expect(file.suggestedFilename()).toBe('melodico-playback.json');
  expect(await readFile(await file.path(), 'utf8')).toBe(text);
  await dialog.getByRole('button', { name: 'Discard report' }).click();
  await expect(page.locator('.diagnostics-status')).toHaveCount(0);
  expect(await storage()).toBe(before);
  expect(sent).toEqual([]);
});

test('observes only the current tab and forgets the report before a cached page returns', async ({
  page,
  browserName
}) => {
  const [id] = await listener(page, 'playback-local', browserName);
  await saveQueue(page, [id]);
  await page.goto('/albums');
  const dialog = await open(page, 'Playback diagnostics');
  await dialog.getByRole('button', { name: 'Start diagnostics' }).click();
  const pill = page.locator('.pill');
  await pill.getByRole('button', { name: 'Play', exact: true }).click();
  await expect
    .poll(async () =>
      pill.locator('.fill span').evaluate((node) => parseFloat((node as HTMLElement).style.width))
    )
    .toBeGreaterThan(2);
  await pill.getByRole('button', { name: 'Pause' }).click();
  await page.getByRole('button', { name: 'Diagnostics active' }).click();
  await dialog.getByRole('button', { name: 'Stop diagnostics' }).click();
  const text = await dialog.getByTestId('playback-report').textContent();
  expect(text).not.toContain('Lungo');
  expect(JSON.parse(text!).music).toMatchObject({
    start_attempts: 1,
    start_result: { success: 1 }
  });
  await page.evaluate(() =>
    dispatchEvent(new PageTransitionEvent('pagehide', { persisted: true }))
  );
  await expect(dialog).toBeHidden();
  await page.evaluate(() =>
    dispatchEvent(new PageTransitionEvent('pageshow', { persisted: true }))
  );
  await expect(page.locator('.diagnostics-status')).toHaveCount(0);
  await open(page, 'Playback diagnostics');
  await expect(dialog.getByRole('button', { name: 'Start diagnostics' })).toBeVisible();
});
