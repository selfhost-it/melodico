import type { Page } from '@playwright/test';
import { newUser, saveQueue } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { albumId } from './library';
import { catalog } from './radio';

// The screenshots of the README (docs/screenshots), on the synthetic library of the test server
// (tests/server.sh). Not a test: it runs only when asked, on Chromium, and rewrites the PNGs:
//   SCREENSHOTS=1 pnpm --dir web test:e2e screenshots --project chromium
// An album without a cover answers 404 to its image, and the browser reports it.
test.use({
  locale: 'en-US',
  viewport: { width: 1440, height: 900 },
  expectedErrors: [/status of 404/]
});

const out = (name: string) =>
  new URL(`../../docs/screenshots/${name}.png`, import.meta.url).pathname;

/** Records a play of `track` that started `ago` seconds ago, for the user signed in. */
async function played(page: Page, track: { id: number; duration_ms: number }, ago: number) {
  const answer = await page.request.post('/api/plays', {
    data: {
      track_id: track.id,
      played_at: Math.floor(Date.now() / 1000) - ago,
      listened_ms: track.duration_ms
    },
    headers: { 'sec-fetch-site': 'same-origin' }
  });
  expect(answer.status()).toBe(204);
}

/** Waits for the animations that end, then saves the page as `name`. */
async function shoot(page: Page, name: string) {
  await checkA11y(page);
  await page.screenshot({ path: out(name), animations: 'disabled' });
}

test('screenshots of the README', async ({ page, browserName }) => {
  test.skip(!process.env.SCREENSHOTS || browserName !== 'chromium', 'only with SCREENSHOTS=1');
  await newUser(page, 'screenshots');
  await catalog(page);
  const album = await albumId(page, 'Ospiti');
  const answer = await page.request.get(`/api/albums/${album}`);
  const { discs } = (await answer.json()) as {
    discs: { tracks: { id: number; duration_ms: number }[] }[];
  };
  const tracks = discs.flatMap((disc) => disc.tracks);
  for (const track of tracks) await played(page, track, 2 * 86_400);
  await played(page, tracks[0], 60);
  // "Resume" shows the album of the saved queue.
  await saveQueue(
    page,
    tracks.map((track) => track.id)
  );

  await page.goto('/');
  const resume = page.getByRole('region', { name: 'Resume' });
  await expect(resume.getByRole('link', { name: 'Ospiti' })).toBeVisible();
  await shoot(page, 'home');

  await page.goto('/albums');
  await expect(page.getByRole('link', { name: 'Ospiti' }).first()).toBeVisible();
  await shoot(page, 'albums');

  await page.goto(`/albums/${album}`);
  await expect(page.getByRole('heading', { level: 1, name: 'Ospiti' })).toBeVisible();
  await shoot(page, 'album');

  await page.goto('/radio');
  await expect(page.getByRole('heading', { level: 1, name: 'Radio' })).toBeVisible();
  await shoot(page, 'radio');
});
