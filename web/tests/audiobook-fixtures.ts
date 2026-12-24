import type { Locator, Page } from '@playwright/test';
import type { Audiobook } from '../src/lib/audiobooks/types';
import { mute, newUser } from './accounts';
import { expect } from './fixtures';

export const bookView = { locale: 'it-IT', viewport: { width: 1440, height: 900 } };

export async function setProgress(page: Page, id: number, position: number) {
  const saved = await page.request.put('/api/audiobooks/' + id + '/progress', {
    headers: { 'sec-fetch-site': 'same-origin' },
    data: { position_ms: position }
  });
  expect(saved.ok()).toBe(true);
}

export async function lighthouse(
  page: Page,
  position?: number,
  role: 'listener' | 'user' = 'user'
) {
  await newUser(page, 'book-page', role);
  const books = async () =>
    (await (await page.request.get('/api/audiobooks?q=Lighthouse')).json()).items as Audiobook[];
  await expect.poll(async () => (await books()).length).toBe(1);
  const { id } = (await books())[0];
  const path = '/audiobooks/' + id;
  if (position !== undefined) await setProgress(page, id, position);
  await page.goto(path);
  const hero = page.getByRole('region', { name: 'Audiolibro', exact: true });
  await expect(hero.getByRole('heading', { name: 'The Lighthouse' })).toBeVisible();
  return { hero, path };
}

export const titles = (slot: Locator) => slot.locator('a[href*="/audiobooks/"]:not([aria-hidden])');
export const grid = (page: Page) => page.getByRole('list', { name: 'Audiolibri' });
export const filters = (page: Page) => page.getByRole('group', { name: 'Filtra per stato' });

export async function library(page: Page) {
  const response = await page.request.get('/api/audiobooks');
  return (await response.json()).items as Audiobook[];
}

export async function startList(page: Page, browser: string, role: 'user' | 'listener' = 'user') {
  await newUser(page, 'books-list', role);
  await mute(page, browser === 'firefox');
  await expect.poll(async () => (await library(page)).length).toBe(3);
  const items = await library(page);
  const book = items.find((b) => b.title === 'The Lighthouse')!;
  await setProgress(page, book.id, 5200);
  return items;
}
