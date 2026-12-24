import type { Locator, Page } from '@playwright/test';
import { fakeDeezer, found, pickEntry } from './deezer-fake';
import { checkA11y, expect, signIn, test } from './fixtures';
import { albumId } from './library';
import { bookPage } from './openlibrary-fake';

test.use({ locale: 'en-US' });

async function narrow(page: Page, panel: Locator, label: string) {
  const field = panel.getByRole('searchbox', { name: label });
  await expect(field).toBeFocused();
  await expect(field).toHaveAttribute('maxlength', '200');
  await page.setViewportSize({ width: 320, height: 800 });
  await expect(field).toBeFocused();
  await expect(field).toBeInViewport({ ratio: 1 });
  await page.keyboard.press('Tab');
  const submit = panel.getByRole('button', { name: 'Search', exact: true });
  await expect(submit).toBeFocused();
  await expect(submit).toBeInViewport({ ratio: 1 });
  await page.keyboard.press('Shift+Tab');
  await expect(field).toBeFocused();
  return field;
}

test.describe('Deezer', () => {
  // The synthetic album has no cover.
  test.use({ expectedErrors: [/status of 404/] });

  test('a late empty response leaves the newer results and selection intact', async ({ page }) => {
    await fakeDeezer(page, found, []);
    await signIn(page);
    await page.goto('/albums/' + (await albumId(page, 'Due rive')));
    let release!: () => void;
    const held = new Promise<void>((resolve) => (release = resolve));
    const search = '**/api/albums/*/deezer/search';
    await page.route(
      search,
      async (route) => {
        await held;
        await route.fallback();
      },
      { times: 1 }
    );
    const started = page.waitForRequest(search);
    await page
      .getByRole('button', { name: 'More actions for Due rive', exact: true })
      .press('Enter');
    await pickEntry(page, 'Search metadata');
    await started;
    const panel = page.getByRole('dialog', { name: 'Metadata from Deezer' });
    const field = await narrow(page, panel, 'Words to search for on Deezer');
    await field.fill('Lago');
    await field.press('Enter');
    const status = panel.locator('[aria-live="polite"][aria-busy]');
    await expect(status).toHaveText('3 results for “Lago”');
    const radios = panel.getByRole('radio');
    await radios.first().press('ArrowDown');
    const late = page.waitForResponse(search);
    release();
    await (await late).finished();
    await checkA11y(page);
    await expect(status).toHaveAttribute('aria-busy', 'false');
    await expect(status).toHaveText('3 results for “Lago”');
    await expect(radios.nth(1)).toBeFocused();
    await expect(radios.nth(1)).toBeChecked();
  });
});

test('Open Library announces an empty search result and accepts another query', async ({
  page
}) => {
  await bookPage(page, true, 'admin', true);
  await page.getByRole('button', { name: 'Search metadata' }).press('Enter');
  const panel = page.getByRole('dialog', { name: 'Metadata from Open Library' });
  const status = panel.getByRole('status');
  await expect(status).toHaveText('3 results for “The Lighthouse Ada”');
  const field = await narrow(page, panel, 'Title, author or ISBN to search on Open Library');
  await field.fill('none');
  await field.press('Enter');
  await expect(status).toContainText('No book found on Open Library');
  await checkA11y(page);
  await field.fill('9780140328721');
  await field.press('Enter');
  await expect(status).toHaveText('1 result for “9780140328721”');
  await expect(field).toBeFocused();
  await expect(panel.getByRole('radio')).toBeChecked();
});
