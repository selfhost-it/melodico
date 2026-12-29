import { newUser } from './accounts';
import { checkA11y, expect, test } from './fixtures';

test.use({ locale: 'en-US' });

for (const total of [481, 500, 501]) {
  test(`a preview of ${total} tracks never asks for more than 500`, async ({ page }) => {
    await newUser(page, 'smart-preview');
    // Keep the real API's limit validation. Expand one synthetic track to exercise the last page.
    const response = await page.request.post('/api/smart/preview?limit=1', {
      headers: { 'sec-fetch-site': 'same-origin' },
      data: { v: 1, match: 'all', rules: [], order: 'rating', limit: null }
    });
    const first = (await response.json()).tracks[0];
    const limits: number[] = [];
    await page.route('**/api/smart/preview?**', async (route) => {
      const limit = Number(new URL(route.request().url()).searchParams.get('limit'));
      limits.push(limit);
      const real = await route.fetch();
      if (!real.ok()) return route.fulfill({ response: real });
      const tracks = Array.from({ length: Math.min(limit, total) }, (_, index) => ({
        ...first,
        id: 10000 + index,
        title: `Preview ${index + 1}`,
        cover_hash: null
      }));
      await route.fulfill({ json: { ...(await real.json()), tracks, total, matched: total } });
    });
    await page.goto('/playlists/new-smart');
    const more = page.getByRole('button', { name: /^Show \d+ more$/ });
    const table = page.getByRole('table', { name: 'Playlist tracks' });
    for (let shown = 40; shown <= 480; shown += 40) {
      await expect(table.locator('[role="row"]')).toHaveCount(shown + 1);
      const count = Math.min(40, total - shown, 500 - shown);
      await expect(more).toHaveText(`Show ${count} more`);
      // Run axe while the page still has both the count and the button.
      if (total > 500 && shown === 40) await checkA11y(page);
      await more.click();
    }
    const last = Math.min(total, 500);
    await expect(table.locator('[role="row"]')).toHaveCount(last + 1);
    await expect(more).toHaveCount(0);
    expect(limits.at(-1)).toBe(last);
    expect(Math.max(...limits)).toBeLessThanOrEqual(500);
    if (total > 500) {
      await expect(page.getByText('Showing 500 of 501 tracks')).toBeVisible();
    }
  });
}
