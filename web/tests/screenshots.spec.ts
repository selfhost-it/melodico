import type { Page } from '@playwright/test';
import { checkA11y, expect, serverInfo, signIn, test } from './fixtures';
import { albumId } from './library';
import { catalog } from './radio';

// With the web app and debug binaries built, regenerate docs/screenshots on a fresh demo library:
//   SCREENSHOTS=1 pnpm --dir web test:e2e screenshots --project chromium
test.use({ locale: 'en-US', viewport: { width: 1440, height: 1090 }, reducedMotion: 'reduce' });

const headers = { 'sec-fetch-site': 'same-origin' };

/** Finish loading the visible art and fonts before checking and capturing the page. */
async function shoot(page: Page, name: string) {
  await page.evaluate(async () => {
    await document.fonts.ready;
    await Promise.all(
      [...document.images]
        .filter((img) => img.getBoundingClientRect().top < innerHeight)
        .map((img) => img.decode())
    );
  });
  await checkA11y(page);
  await page.screenshot({
    path: new URL(`../../docs/screenshots/${name}.png`, import.meta.url).pathname,
    animations: 'disabled'
  });
}

test('screenshots of the README', async ({ page, browserName }) => {
  test.skip(
    process.env.SCREENSHOTS !== '1' || browserName !== 'chromium',
    'only with SCREENSHOTS=1'
  );
  await signIn(page);
  await catalog(page);
  // Show the server as it appears behind an HTTPS proxy.
  await serverInfo(page, { secure_context: true });
  const profile = await page.request.put('/api/me/profile', {
    headers,
    data: { display_name: 'Sofia', email: null }
  });
  expect(profile.status()).toBe(200);
  const album = await albumId(page, 'Neon Tide');
  const answer = await page.request.get(`/api/albums/${album}`);
  const { discs } = (await answer.json()) as {
    discs: { tracks: { id: number; duration_ms: number }[] }[];
  };
  const tracks = discs.flatMap((disc) => disc.tracks);
  const now = Math.floor(Date.now() / 1000);
  for (const [i, track] of tracks.entries()) {
    const rating = await page.request.put(`/api/ratings/track/${track.id}`, {
      headers,
      data: { rating: [5, 4, 5, 3][i % 4] }
    });
    expect(rating.status()).toBe(204);
    for (const days of [1, 2, 4, 6, 8, 12]) {
      const play = await page.request.post('/api/plays', {
        headers,
        data: {
          track_id: track.id,
          played_at: now - days * 86400 - (days % 4) * 3600 - (tracks.length - i) * 300,
          listened_ms: track.duration_ms
        }
      });
      expect(play.status()).toBe(204);
    }
  }
  const queue = await page.request.put('/api/me/queue', {
    headers,
    data: { track_ids: tracks.map((track) => track.id), current_index: 2, position_ms: 82000 }
  });
  expect(queue.status()).toBe(204);

  const favorite = await page.request.put('/api/radio/favorites/e2e-roma-jazz', { headers });
  expect(favorite.status()).toBe(204);
  const playlist = await page.request.post('/api/playlists', {
    headers,
    data: {
      name: 'Late night',
      smart: {
        v: 1,
        match: 'all',
        rules: [{ field: 'rating', op: 'gte', value: 4 }],
        order: 'rating',
        limit: 50
      }
    }
  });
  expect(playlist.status()).toBe(201);

  await page.goto('/');
  await expect(page.getByRole('heading', { level: 1 })).toContainText('Sofia');
  await expect(page.getByText('Roma Jazz').first()).toBeVisible();
  await shoot(page, 'home');

  await page.setViewportSize({ width: 1440, height: 948 });
  await page.goto('/albums');
  await expect(page.getByRole('link', { name: 'Afterglow Tapes' }).first()).toBeVisible();
  await expect(page.locator('main img[src*="/api/images/album/"]')).toHaveCount(16);
  await shoot(page, 'albums');

  await page.goto(`/albums/${album}`);
  await expect(page.getByRole('heading', { level: 1, name: 'Neon Tide' })).toBeVisible();
  await shoot(page, 'album');

  await page.setViewportSize({ width: 1440, height: 1160 });
  await page.goto('/radio');
  await expect(page.getByRole('button', { name: /^Europe: 4/ })).toBeVisible();
  await shoot(page, 'radio');
});
