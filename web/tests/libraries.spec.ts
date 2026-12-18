import type { Page } from '@playwright/test';
import { userWith } from './accounts';
import { checkA11y, expect, homeHeading, test } from './fixtures';

// A user without some of the libraries: the pages ask the server for none of
// their data, so no request gets 403.
test.use({ locale: 'it-IT' });

/** The requests of `page` that got 403 from now on. */
function refused(page: Page): string[] {
  const urls: string[] = [];
  page.on('response', (response) => {
    if (response.status() === 403) urls.push(new URL(response.url()).pathname);
  });
  return urls;
}

test('a user of the radio alone asks for no queue of music', async ({
  page,
  playwright,
  baseURL
}) => {
  const admin = await playwright.request.newContext({ baseURL });
  await userWith(page, admin, 'solo-radio', { music: false, audiobooks: false, radio: true });
  const forbidden = refused(page);
  const queue: string[] = [];
  page.on('request', (request) => {
    if (new URL(request.url()).pathname === '/api/me/queue') queue.push(request.method());
  });
  await page.goto('/');
  await expect(page.getByRole('heading', { level: 1, name: homeHeading })).toBeVisible();
  await expect(page.getByText('Ultima radio')).toBeVisible();
  await checkA11y(page);
  expect(queue).toEqual([]);
  expect(forbidden).toEqual([]);
});

test('a user without the radio sees why on the Radio page', async ({
  page,
  playwright,
  baseURL
}) => {
  const admin = await playwright.request.newContext({ baseURL });
  await userWith(page, admin, 'senza-radio', {
    music: true,
    audiobooks: false,
    radio: false
  });
  const forbidden = refused(page);
  await page.goto('/radio');
  await expect(
    page.getByRole('heading', { name: 'La radio non è disponibile per questo account' })
  ).toBeVisible();
  await expect(page.getByText('Chiedi all’amministratore del server di attivarla.')).toBeVisible();
  await expect(page.getByRole('searchbox', { name: 'Cerca un luogo o una stazione' })).toHaveCount(
    0
  );
  await checkA11y(page);
  await page.getByRole('link', { name: 'Vai alla Home' }).click();
  await expect(page.getByRole('heading', { level: 1, name: homeHeading })).toBeVisible();
  expect(forbidden).toEqual([]);
});
