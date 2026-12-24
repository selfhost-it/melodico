import { expect, type Page, type Request } from '@playwright/test';
import { emit, trackEvents } from '../tests/track-events';
import { PAGE, TOTAL, track, trackPages } from '../tests/track-pages';
import type { Measure } from './memory';
import { timed } from './track-cache';
import { loadRest, openAlbums } from './track-path';

async function server(page: Page) {
  const pages = trackPages();
  const traffic = { pages: 0, counts: 0, bytes: 0, aborted: 0 };
  const inflight = new Map<Request, number>();
  const pending = Promise.withResolvers<void>();
  const release = Promise.withResolvers<void>();
  let version = 0;
  page.on('requestfinished', (request) => {
    traffic.bytes += inflight.get(request) ?? 0;
    inflight.delete(request);
  });
  page.on('requestfailed', (request) => {
    if (inflight.delete(request)) traffic.aborted++;
  });

  await page.route(
    (url) => url.pathname === '/api/tracks' || url.pathname === '/api/tracks/count',
    async (route) => {
      const request = route.request();
      expect(request.method()).toBe('GET');
      const { pathname, searchParams: query } = new URL(request.url());
      let body;
      if (pathname === '/api/tracks/count') {
        traffic.counts++;
        body = JSON.stringify({ total: TOTAL });
      } else {
        expect(query.get('limit')).toBe(String(PAGE));
        traffic.pages++;
        const cursor = query.get('cursor');
        if (query.has('favorites')) {
          body = JSON.stringify({ items: [track(0)], next: null, total: 1 });
          inflight.set(request, Buffer.byteLength(body));
          pending.resolve();
          await release.promise;
        } else {
          const index = cursor ? Number(cursor.split('-')[1]) : 0;
          if (cursor) expect(cursor).toBe(`${version}-${index}`);
          body = pages[index].replace(`"next":"${index + 1}"`, `"next":"${version}-${index + 1}"`);
          if (!index) body = body.replace('"Brano 1"', `"Version ${version}"`);
        }
      }
      if (!query.has('favorites') || pathname === '/api/tracks/count') {
        inflight.set(request, Buffer.byteLength(body));
      }
      await route.fulfill({ status: 200, body, contentType: 'application/json' });
    }
  );
  return { traffic, inflight, advance: () => ++version, pending, release };
}

export async function trackRefresh(page: Page, measure: Measure) {
  await trackEvents(page);
  const { link } = await openAlbums(page);
  const { traffic, inflight, advance, pending, release } = await server(page);
  const table = page.getByRole('table', { name: 'Tracks' });
  const first = table.locator('[data-index="0"]');
  async function record(phase: string, action: () => Promise<void>) {
    const before = { ...traffic };
    let work: Awaited<ReturnType<typeof timed>> | undefined;
    await measure(phase, async () => {
      work = await timed(page, action);
    });
    await expect.poll(() => inflight.size).toBe(0);
    const diff = {
      phase,
      pages: traffic.pages - before.pages,
      counts: traffic.counts - before.counts,
      bytes: traffic.bytes - before.bytes,
      aborted: traffic.aborted - before.aborted,
      rows: Number(await table.getAttribute('aria-rowcount')) - 1
    };
    console.log(JSON.stringify({ ...diff, ...work }));
    return diff;
  }

  async function toEnd() {
    await loadRest(page);
    await table.locator('.scroller').evaluate((el) => (el.scrollTop = 0));
    await expect(first).toBeAttached();
  }
  const initial = await record('load', async () => {
    await link.click();
    await expect(first).toContainText('Version 0');
    await toEnd();
  });
  expect(initial.pages).toBe(TOTAL / PAGE);
  for (const [field, path, selector] of [
    ['rating', 'ratings', '.star:last-child'],
    ['favorite', 'favorites', '.heart']
  ] as const) {
    // The local PUT and its echo share the same batch.
    const url = `**/api/${path}/track/2`;
    const control = table.locator(`[data-index="1"] ${selector}`);
    const changed = await record(field, async () => {
      await page.route(url, async (route) => {
        expect(route.request().method()).toBe('PUT');
        await emit(page, {
          name: 'userdata.changed',
          data: { kind: 'track', id: 2, [field]: field === 'rating' ? 5 : true }
        });
        await route.fulfill({ status: 204 });
      });
      const response = page.waitForResponse(url);
      await control.click();
      expect((await response).status()).toBe(204);
      await expect(control).toHaveAttribute('aria-pressed', 'true');
    });
    await expect(control).toHaveAttribute('aria-pressed', 'true');
    expect(changed.pages).toBe(0);
  }

  const scan = (state: string) => ({ name: 'job.finished', data: { kind: 'scan', id: 7, state } });
  const library = { name: 'library.changed' };
  const phases = {
    scan: [scan('done')],
    failed: [scan('failed')],
    burst: [library, scan('cancelled'), library],
    reconnect: [{ name: 'error' }],
    rights: [{ name: 'rights.changed' }]
  };
  for (const [phase, events] of Object.entries(phases)) {
    const version = advance();
    const refreshed = await record(phase, async () => {
      await emit(page, ...events);
      await expect(first).toContainText(`Version ${version}`, { timeout: 60_000 });
    });
    if (phase === 'rights') {
      const remaining = await record('deferred', toEnd);
      expect(refreshed.pages + remaining.pages).toBe(TOTAL / PAGE);
    } else expect(refreshed.rows).toBe(TOTAL);
  }

  const status = page.getByRole('group', { name: 'Filter by status' });
  const version = advance();
  await record('switch', async () => {
    await status.getByRole('button', { name: /^Favorites/ }).click();
    await pending.promise;
    try {
      await status.getByRole('button', { name: /^All/ }).click();
      await expect(first).toContainText(`Version ${version}`);
    } finally {
      release.resolve();
    }
  });
  await expect(first).toContainText(`Version ${version}`);
}
