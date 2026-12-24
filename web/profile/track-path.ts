import { expect, type Page } from '@playwright/test';
import { signIn } from '../tests/fixtures';
import { PAGE, TOTAL, trackPages } from '../tests/track-pages';
import type { Measure } from './memory';

export async function openAlbums(page: Page) {
  await signIn(page);
  await expect
    .poll(
      async () => {
        const response = await page.request.get('/api/library/scan');
        expect(response.status()).toBe(200);
        return (await response.json()).last?.state;
      },
      { timeout: 30_000 }
    )
    .toBe('done');
  await page.route('**/api/images/**', (route) => route.fulfill({ status: 204 }));
  await page.goto('/albums');
  const nav = page.getByRole('navigation', { name: 'Main navigation' });
  const link = nav.getByRole('link', { name: 'Tracks', exact: true });
  await expect(link).toBeVisible();

  return { link, nav };
}

export function loadRest(page: Page) {
  return page.evaluate(async (total) => {
    const scroller = document.querySelector<HTMLElement>('.scroller')!;
    const table = document.querySelector('[role="table"]')!;
    const until = performance.now() + 90_000;
    while (table.getAttribute('aria-rowcount') !== String(total + 1)) {
      if (performance.now() > until) throw new Error('Tracks did not finish loading');
      scroller.scrollTop = scroller.scrollHeight;
      await new Promise(requestAnimationFrame);
    }
  }, TOTAL);
}

export async function signOut(page: Page, measure: Measure) {
  const nav = page.getByRole('navigation', { name: 'Main navigation' });
  await measure('sign out', async () => {
    await nav.getByRole('button', { name: /Administrator/ }).click();
    const response = page.waitForResponse('**/api/auth/logout');
    await page.getByRole('menuitem', { name: 'Sign out' }).click();
    expect((await response).status()).toBe(204);
    await expect(page).toHaveURL(/\/login$/);
  });
  await measure('signed out idle', undefined, true);
}

/** One shared set of synthetic response bodies. The browser parses a new copy for each sort. */
export async function listTraffic(page: Page) {
  const pages = trackPages();
  const first = JSON.parse(pages[0]) as { items: { favorite: boolean }[] };
  const favorites = first.items.filter((item) => item.favorite);
  const filtered = JSON.stringify({ items: favorites, next: null, total: favorites.length });
  const traffic = { pages: 0, counts: 0, bytes: 0 };
  let sort = 'artist';
  let cursor = 0;
  let returning = false;
  await page.route(
    (url) => url.pathname === '/api/tracks' || url.pathname === '/api/tracks/count',
    async (route) => {
      const { pathname, searchParams: query } = new URL(route.request().url());
      const count = pathname === '/api/tracks/count';
      expect(route.request().method()).toBe('GET');
      let body;
      if (count) {
        body = JSON.stringify({ total: TOTAL });
        traffic.counts++;
      } else {
        expect(query.get('limit')).toBe(String(PAGE));
        expect(query.get('sort')).toBe(sort);
        expect(Number(query.get('cursor'))).toBe(cursor);
        body = query.has('favorites') ? filtered : pages[cursor];
        // Mark the new response so a previous result cannot end the measurement early.
        if (returning && !cursor) body = body.replace('"Brano 1"', '"Updated 1"');
        cursor++;
        traffic.pages++;
      }
      traffic.bytes += Buffer.byteLength(body);
      await route.fulfill({ status: 200, body, contentType: 'application/json' });
    }
  );
  return {
    traffic,
    favorites: favorites.length,
    begin(next: string, refresh = false) {
      sort = next;
      cursor = 0;
      returning = refresh;
    }
  };
}
