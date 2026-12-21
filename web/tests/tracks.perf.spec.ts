import { newUser } from './accounts';
import { expect, test } from './fixtures';

// The long tasks of a scroll through the Tracks page with 100,000 tracks. The test server
// has the small edge library, so GET /api/tracks answers with tracks in the shape of perf100k (formats in
// its proportions, 874 artists, 8,000 albums of 12 or 13 tracks, years 1960–2025), 500 a page with a
// cursor as the server gives them: the page loads the next one as the user scrolls.
// Project "perf" of playwright.config.ts runs it on Chromium, after the three browsers and one test at a
// time, as virtual.perf.spec.ts.

const TOTAL = 100_000;
const PAGE = 500;
const formats = [
  [35, 'flac', 16, 44100, 900, true],
  [20, 'mp3', null, 44100, 320, false],
  [15, 'mp3', null, 44100, 245, false],
  [10, 'aac', null, 44100, 256, false],
  [6, 'flac', 24, 96000, 2950, true],
  [4, 'alac', 16, 44100, 850, true],
  [3, 'opus', null, 48000, 160, false],
  [3, 'vorbis', null, 44100, 192, false],
  [4, 'wav', 16, 44100, 1411, true]
] as const;

function track(i: number) {
  const album = Math.floor(i / 12.5);
  const artist = album % 874;
  let f = (album * 37) % 100;
  const [, codec, bit_depth, sample_rate, bitrate, lossless] = formats.find(
    ([share]) => (f -= share) < 0
  )!;
  return {
    id: i + 1,
    title: `Brano ${i + 1}`,
    artists: [{ id: artist + 1, name: `Artista ${artist + 1}` }],
    guests: i % 9 === 0 ? [{ id: 900, name: 'Ospite' }] : [],
    album: `Album ${album + 1}`,
    album_id: album + 1,
    genres: [{ id: (album % 20) + 1, name: `Genere ${(album % 20) + 1}` }],
    year: 1960 + (album % 66),
    added_at: 1_765_000_000 - i * 60,
    duration_ms: 120_000 + (i % 240) * 1000,
    file_size: 4_000_000 + (i % 500) * 10_000,
    quality: { codec, bit_depth, sample_rate, bitrate, lossless, hires: bit_depth === 24 },
    replay_gain: { track_gain: -6.5, track_peak: 0.95, album_gain: -5.2, album_peak: 0.99 },
    rating: i % 6,
    favorite: i % 11 === 0,
    disabled: i % 97 === 0,
    plays: i % 40,
    last_played_at: i % 3 === 0 ? null : 1_765_000_000 - i * 30,
    disc: 1,
    number: (i % 12) + 1
  };
}

test('scrolling 100,000 tracks does not block the main thread', async ({ page }) => {
  // Up to three scrolls through 200 pages.
  test.setTimeout(240_000);
  await newUser(page, 'tracks-scroll');
  const pages = Array.from({ length: TOTAL / PAGE }, (_, p) =>
    JSON.stringify({
      items: Array.from({ length: PAGE }, (_, i) => track(p * PAGE + i)),
      next: (p + 1) * PAGE < TOTAL ? String(p + 1) : null,
      total: TOTAL
    })
  );
  await page.route('**/api/tracks?**', (route) => {
    const query = new URL(route.request().url()).searchParams;
    return query.get('limit') === '1'
      ? route.fulfill({ json: { items: [], next: null, total: TOTAL } })
      : route.fulfill({
          body: pages[Number(query.get('cursor')) || 0],
          contentType: 'application/json'
        });
  });
  // The albums of the mock have no cover on the server.
  await page.route('**/api/images/**', (route) => route.fulfill({ status: 204 }));
  const open = async () => {
    await page.goto('/tracks');
    const table = page.getByRole('table', { name: 'Tracks' });
    await expect(table).toHaveAttribute('aria-rowcount', String(PAGE + 1));
    await expect(table.getByRole('row').nth(1)).toContainText('Brano');
  };
  // Down to the end, page after page, then one flick down and jumps across the list, as in
  // virtual.spec.ts.
  const scroll = () =>
    page.evaluate(async (total) => {
      const tasks: number[] = [];
      const observer = new PerformanceObserver((list) => {
        for (const e of list.getEntries()) tasks.push(e.duration);
      });
      observer.observe({ type: 'longtask' });
      const frame = () => new Promise((r) => requestAnimationFrame(r));
      const scroller = document.querySelector<HTMLElement>('.scroller')!;
      const table = document.querySelector('[role="table"]')!;
      const until = performance.now() + 90_000;
      while (table.getAttribute('aria-rowcount') !== String(total + 1)) {
        if (performance.now() > until) throw new Error('the 200 pages did not load in 90 s');
        scroller.scrollTop = scroller.scrollHeight;
        await frame();
      }
      scroller.scrollTop = 0;
      await frame();
      for (let i = 0; i < 120; i++) {
        scroller.scrollTop += 900;
        await frame();
      }
      for (const f of [0.25, 0.5, 0.75, 1, 0]) {
        scroller.scrollTop = f * scroller.scrollHeight;
        await frame();
        await frame();
      }
      await new Promise((r) => setTimeout(r, 200));
      observer.disconnect();
      return tasks;
    }, TOTAL);
  // The budget is no long task over 50 ms, with three attempts on a busy CI machine.
  const attempts: number[][] = [];
  for (let i = 0; i < 3 && attempts.at(-1)?.length !== 0; i++) {
    await open();
    attempts.push(await scroll());
  }
  expect(attempts.at(-1), `long tasks of each attempt: ${JSON.stringify(attempts)}`).toEqual([]);
});
