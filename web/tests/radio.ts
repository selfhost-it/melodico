import type { Page } from '@playwright/test';
import { expect } from './fixtures';

/** Waits for tests/server.sh to load the radio catalog of tests/radio.sql: six stations. */
export async function catalog(page: Page): Promise<void> {
  await expect(async () => {
    const answer = await page.request.get('/api/radio/overview');
    expect(((await answer.json()) as { stations: number }).stations).toBe(6);
  }).toPass();
}
