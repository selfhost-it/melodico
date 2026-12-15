import type { Page } from '@playwright/test';
import { expect } from './fixtures';

/** The id of the album called `title`, once the scan of the test server has found it. */
export async function albumId(page: Page, title: string): Promise<number> {
  let id: number | undefined;
  await expect
    .poll(async () => {
      const answer = await page.request.get('/api/albums?limit=500');
      const { items } = (await answer.json()) as { items: { id: number; title: string }[] };
      id = items.find((a) => a.title === title)?.id;
      return id;
    })
    .toBeDefined();
  return id!;
}

/** The id of the track `title` (of `album` if given), once the scan of the test server has found it. */
export async function trackId(page: Page, title: string, album?: string): Promise<number> {
  let id: number | undefined;
  await expect
    .poll(async () => {
      const answer = await page.request.get('/api/tracks?limit=500');
      const { items } = (await answer.json()) as {
        items: { id: number; title: string; album: string }[];
      };
      id = items.find((t) => t.title === title && (!album || t.album === album))?.id;
      return id;
    })
    .toBeDefined();
  return id!;
}
