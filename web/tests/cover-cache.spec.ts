import type { Page } from '@playwright/test';
import { newUser } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { countingProxy } from './proxy';

// A cover comes with its hash in the address (`v=`) and the server lets the browser keep it for a
// year: a reload of the page asks the server for none of the covers it already has. The page goes
// through a counting proxy, since Playwright reports a request the cache answers as a request too.
test.use({ locale: 'it-IT' });

// WebKit reports the live events a reload cuts short as blocked (console.ts), here on the port of the proxy.
test.use({
  expectedErrors: [
    /^(?:(?:Fetch API|EventSource) cannot load https?:\/)?\/127\.0\.0\.1:\d+\/api\/\S* due to access control checks\.?$/
  ]
});

const IMMUTABLE = 'private, max-age=31536000, immutable';

/**
 * Waits until every cover on screen has its image loaded. Lazy images below the fold do not count:
 * Firefox and WebKit load them late or never. The test server makes each WebP at its first request.
 */
async function coversLoaded(page: Page): Promise<void> {
  await expect
    .poll(
      () =>
        page.evaluate(() => {
          const images = [...document.querySelectorAll('[data-album] .cover img')].filter((img) => {
            const box = img.getBoundingClientRect();
            return box.bottom > 0 && box.top < innerHeight && box.width > 0;
          }) as HTMLImageElement[];
          return images.length > 0 && images.every((img) => img.complete && img.naturalWidth > 0);
        }),
      { timeout: 15_000 }
    )
    .toBe(true);
}

test('a reload takes the covers from the browser cache', async ({ page, keepCoop, baseURL }) => {
  // No route may stay: with one, Playwright turns the HTTP cache off. The proxy drops COOP instead.
  await keepCoop();
  const proxy = await countingProxy(baseURL!);
  try {
    await newUser(page, 'cover-cache');
    const genres = (await (await page.request.get('/api/genres')).json()) as {
      id: number;
      name: string;
    }[];
    // Ambient sorted by title starts with Blu and Giallo, two albums with a cover.
    const { id } = genres.find((genre) => genre.name === 'Ambient')!;
    await page.goto(`${proxy.url}/albums?sort=title&genre=${id}`);
    await coversLoaded(page);

    const images = () => proxy.log.filter((hit) => hit.url.includes('/api/images/'));
    // Every cover has reached the browser before the reload, so none is cut and asked again.
    await expect
      .poll(() => images().length > 0 && images().every((hit) => hit.done), { timeout: 15_000 })
      .toBe(true);
    const first = images();
    for (const hit of first) {
      expect(hit.url).toContain('v=');
      expect(hit.status, hit.url).toBe(200);
      expect(hit.cacheControl, hit.url).toBe(IMMUTABLE);
    }
    await checkA11y(page);

    const mark = proxy.log.length;
    await page.reload();
    await coversLoaded(page);
    const urls = new Set(first.map((hit) => hit.url));
    const again = proxy.log.slice(mark).filter((hit) => urls.has(hit.url));
    expect(again.map((hit) => hit.url)).toEqual([]);
  } finally {
    // The page first: an app left open reconnects to the closed port and logs errors.
    await page.close();
    await proxy.close();
  }
});
