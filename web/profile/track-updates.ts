import { expect, type Page } from '@playwright/test';
import { emit, trackEvents } from '../tests/track-events';
import { PAGE, TOTAL } from '../tests/track-pages';
import type { Measure } from './memory';
import { select, timed } from './track-cache';
import { listTraffic, loadRest, openAlbums } from './track-path';

export async function trackUpdates(page: Page, measure: Measure) {
  await trackEvents(page);
  const { link } = await openAlbums(page);
  const { traffic, begin } = await listTraffic(page);
  const table = page.getByRole('table', { name: 'Tracks' });
  const tab = await page.context().newCDPSession(page);
  async function record(phase: string, action: () => Promise<void>) {
    const before = { ...traffic };
    await measure(phase, async () => {
      await tab.send('HeapProfiler.startSampling', {
        samplingInterval: 16384,
        includeObjectsCollectedByMajorGC: true,
        includeObjectsCollectedByMinorGC: true
      });
      const work = await timed(page, action);
      const { profile } = await tab.send('HeapProfiler.stopSampling');
      const allocated = profile.samples.reduce((sum, sample) => sum + sample.size, 0);
      console.log(
        JSON.stringify({
          phase,
          allocated,
          pages: traffic.pages - before.pages,
          counts: traffic.counts - before.counts,
          ...work
        })
      );
    });
  }

  async function changes(size: number) {
    await record(`select ${size}`, () => select(page));
    const pages = traffic.pages;
    await record(`rate ${size}`, async () => {
      // A burst of 20 changes, spread across the list, finishing on a visible row.
      const events = Array.from({ length: 20 }, (_, i) => ({
        name: 'userdata.changed',
        data: { kind: 'track', id: 2 + ((19 - i) * size) / 20, rating: 5 }
      }));
      await emit(page, ...events);
      await expect(table.locator('[data-index="1"] .star').last()).toHaveAttribute(
        'aria-pressed',
        'true'
      );
    });
    expect(traffic.pages).toBe(pages);
  }

  await record('artist first', async () => {
    await link.click();
    await expect(table).toHaveAttribute('aria-rowcount', String(PAGE + 1));
  });
  await changes(PAGE);
  await record('artist all', async () => {
    await loadRest(page);
    await table.locator('.scroller').evaluate((el) => (el.scrollTop = 0));
    await expect(table.locator('[data-index="1"]')).toContainText('Brano 2');
  });
  expect(traffic.pages).toBe(TOTAL / PAGE);
  await emit(page, { name: 'userdata.changed', data: { kind: 'track', id: 2, rating: 1 } });
  await expect(table.locator('[data-index="1"] .star').first()).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  await changes(TOTAL);
  begin('title');
  await record('title first', async () => {
    await table.getByRole('button', { name: /^Sort by title,/ }).click();
    await expect(table).toHaveAttribute('aria-rowcount', String(PAGE + 1));
  });
  expect(traffic.pages).toBe(TOTAL / PAGE + 1);
}
