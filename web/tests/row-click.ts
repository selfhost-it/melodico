import type { Locator, Page } from '@playwright/test';
import { queued, type Queue } from './accounts';
import { expect } from './fixtures';

// Helpers of the tests of a click on the row of a track (album-row-click.spec.ts, row-click.spec.ts).

/** No stream answers: a track that starts keeps loading, so the queue stays there however short it is. */
export async function holdStreams(page: Page): Promise<void> {
  await page.route('**/api/tracks/*/stream?**', () => {});
}

/**
 * Two clicks on `target`: the first starts the track of the row, the second pauses it, as its Play button
 * `play` says. Returns the queue.
 */
export async function startAndPause(page: Page, target: Locator, play: Locator): Promise<Queue> {
  await target.click();
  await expect(play).toHaveAccessibleName(/^(Pause|Metti in pausa) /);
  const queue = await queued(page, () => target.click());
  await expect(play).toHaveAccessibleName(/^(Play|Riproduci) /);
  return queue;
}
