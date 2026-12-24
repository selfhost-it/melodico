import { expect, type Page } from '@playwright/test';
import { PAGE, TOTAL } from '../tests/track-pages';
import type { Measure } from './memory';
import { listTraffic, loadRest, openAlbums, signOut } from './track-path';

/** Sample one parsed object per response without keeping the tracks alive ourselves. */
async function watchRows(page: Page) {
  return page.evaluateHandle(() => {
    const rows = new Map<string, WeakRef<object>[]>();
    const json = Response.prototype.json;
    Response.prototype.json = async function (this: Response) {
      const data = await json.call(this);
      if (this.url) {
        const { pathname, searchParams } = new URL(this.url);
        if (pathname === '/api/tracks' && searchParams.get('limit') === '500' && data.items[0]) {
          const key = searchParams.has('favorites') ? 'favorites' : searchParams.get('sort')!;
          const samples = rows.get(key) ?? [];
          samples.push(new WeakRef(data.items[0]));
          rows.set(key, samples);
        }
      }
      return data;
    };
    return () =>
      Object.fromEntries(
        Array.from(rows, ([key, samples]) => [
          key,
          { parsed: samples.length, alive: samples.filter((r) => r.deref()).length }
        ])
      );
  });
}

export async function timed(page: Page, action: () => Promise<void>) {
  const watch = await page.evaluateHandle(() => {
    const tasks: number[] = [];
    const observer = new PerformanceObserver((list) => {
      for (const e of list.getEntries()) tasks.push(e.duration);
    });
    observer.observe({ type: 'longtask' });
    return () => {
      for (const e of observer.takeRecords()) tasks.push(e.duration);
      observer.disconnect();
      return tasks;
    };
  });
  const start = performance.now();
  await action();
  const elapsedMs = performance.now() - start;
  const longTasksMs = await watch.evaluate((stop) => stop());
  await watch.dispose();
  return { elapsedMs, longTasksMs };
}

/** Time from programmatic click to the corresponding DOM update, once per frame. */
export async function select(page: Page) {
  const toggleMs = await page.evaluate(async () => {
    const times: number[] = [];
    for (let i = 0; i < 20; i++) {
      await new Promise(requestAnimationFrame);
      const box = document.querySelector<HTMLElement>('[data-index="1"] [role="checkbox"]')!;
      await new Promise<void>((resolve) => {
        const observer = new MutationObserver(() => {
          times.push(performance.now() - start);
          observer.disconnect();
          resolve();
        });
        observer.observe(box, { attributeFilter: ['aria-checked'] });
        const start = performance.now();
        box.click();
      });
      if (box.getAttribute('aria-checked') !== String(i % 2 === 0)) throw new Error('Bad toggle');
    }
    return times;
  });
  console.log(JSON.stringify({ toggleMs }));
}

export async function trackCache(page: Page, measure: Measure) {
  const { link, nav } = await openAlbums(page);
  const rows = await watchRows(page);
  const { traffic, favorites, begin } = await listTraffic(page);
  const table = page.getByRole('table', { name: 'Tracks' });
  const status = page.getByRole('group', { name: 'Filter by status' });
  const record: Measure = async (phase, action, rest) => {
    const before = { ...traffic };
    let work: Awaited<ReturnType<typeof timed>> | undefined;
    await measure(
      phase,
      async () => {
        if (action) work = await timed(page, action);
      },
      rest
    );
    console.log(
      JSON.stringify({
        phase,
        pages: traffic.pages - before.pages,
        counts: traffic.counts - before.counts,
        bytes: traffic.bytes - before.bytes,
        rows: await rows.evaluate((sample) => sample()),
        ...work
      })
    );
  };

  await record('albums');
  for (const sort of ['artist', 'title', 'album']) {
    begin(sort);
    const start = traffic.pages;
    await record(`${sort} first`, async () => {
      const button = table.getByRole('button', { name: new RegExp(`^Sort by ${sort},`) });
      await (sort === 'artist' ? link : button).click();
      await expect(button).toHaveAttribute('aria-pressed', 'true');
      await expect(table).toHaveAttribute('aria-rowcount', String(PAGE + 1));
    });
    expect(traffic.pages - start).toBe(1);
    if (sort === 'artist') await record('select 500', () => select(page));
    await record(`${sort} all`, async () => {
      await loadRest(page);
      await table.locator('.scroller').evaluate((el) => (el.scrollTop = 0));
      await expect(table.locator('[data-index="0"]')).toContainText('Brano 1');
    });
    expect(traffic.pages - start).toBe(TOTAL / PAGE);
    if (sort === 'artist') await record('select 100000', () => select(page));
  }

  const parsed = await rows.evaluate((sample) => sample());
  for (const sort of ['artist', 'title', 'album']) expect(parsed[sort].parsed).toBe(TOTAL / PAGE);
  begin('album');
  await record('favorites', async () => {
    await status.getByRole('button', { name: /^Favorites/ }).click();
    await expect(table).toHaveAttribute('aria-rowcount', String(favorites + 1));
  });
  begin('album', true);
  await record('return to all', async () => {
    await status.getByRole('button', { name: /^All/ }).click();
    await expect(table.locator('[data-index="0"]')).toContainText('Updated 1', {
      timeout: 90_000
    });
  });
  await record('leave tracks', async () => {
    await nav.getByRole('link', { name: 'Albums', exact: true }).click();
    await expect(table).toHaveCount(0);
  });
  await record('away idle', undefined, true);
  await signOut(page, record);
  await rows.dispose();
}
