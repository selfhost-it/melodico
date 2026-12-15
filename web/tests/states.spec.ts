import { devURL } from './dev';
import { checkA11y, expect, test } from './fixtures';

// The loading, empty and error states of a page.
test.use({ baseURL: devURL });

test('a page shows loading, empty and error, and "Try again" loads it again', async ({ page }) => {
  await page.goto('/dev/states');
  await expect(page.getByRole('heading', { level: 1, name: 'Page states' })).toBeVisible();
  const loading = page.getByRole('region', { name: 'Loading' });
  await expect(loading.locator('[aria-busy="true"]')).toContainText('Loading');
  await expect(loading.getByText('Content')).toHaveCount(0);
  await expect(page.getByRole('region', { name: 'Empty' })).toContainText('No albums yet');
  const failed = page.getByRole('region', { name: 'Error' });
  await expect(failed.getByRole('alert')).toContainText('The page could not be loaded');
  await checkA11y(page);
  await failed.getByRole('button', { name: 'Try again' }).click();
  await expect(failed.getByText('Loaded after 1 retry')).toBeVisible();
});
