import { checkA11y, expect, signIn, test } from './fixtures';
import { albumId } from './library';

// The fresh server starts with a synthetic collection, no previous catalog and
// no provider access. The two gapless tracks have no year in their audio tags.
test('a full scan recovers the album year from the collection offline', async ({ page }) => {
  await signIn(page);
  await expect
    .poll(async () => {
      const response = await page.request.get('/api/library/scan');
      const scan = await response.json();
      return (scan.last_full ?? scan.last)?.state;
    })
    .toBe('done');
  await page.goto('/settings/library');
  await expect(page.getByRole('button', { name: 'Scan now' })).toBeVisible();
  await checkA11y(page);

  const id = await albumId(page, 'Senza pause');
  await page.goto(`/albums/${id}`);
  const album = page.getByRole('region', { name: 'Senza pause' });
  await expect(album.getByText('1987', { exact: true })).toBeVisible();
  await checkA11y(page);
});
