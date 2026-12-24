import type { Page } from '@playwright/test';
import type { Audiobook } from '../src/lib/audiobooks/types';
import { expect } from './fixtures';
const headers = { 'sec-fetch-site': 'same-origin' };
export async function progress(
  page: Pick<Page, 'request'>,
  title: string,
  position: number | 'end'
) {
  const { items } = (await (await page.request.get('/api/audiobooks')).json()) as {
    items: Audiobook[];
  };
  const book = items.find((b) => b.title === title)!;
  const response = await page.request.put('/api/audiobooks/' + book.id + '/progress', {
    headers,
    data: { position_ms: position === 'end' ? book.duration_ms : position }
  });
  expect(response.ok()).toBe(true);
  return book;
}
