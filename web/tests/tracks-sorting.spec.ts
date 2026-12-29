import type { Locator } from '@playwright/test';
import { newUser } from './accounts';
import { expect, test } from './fixtures';

async function clipped(table: Locator) {
  return table.evaluate((element) => {
    const cells = element.querySelectorAll('[data-index="0"] [role="cell"]');
    const issues: string[] = [];
    element.querySelectorAll('[role="columnheader"]').forEach((header, i) => {
      const area = header.getBoundingClientRect();
      header.querySelectorAll('button[aria-pressed] svg').forEach((svg) => {
        const icon = svg.getBoundingClientRect();
        if (icon.width < 14 || icon.left < area.left - 1 || icon.right > area.right + 1)
          issues.push(`clipped arrow in ${header.textContent}`);
      });
      if (header.classList.contains('numeric')) {
        const value = cells[i]?.getBoundingClientRect();
        if (!value || Math.abs(value.right - area.right) > 1)
          issues.push(`misaligned ${header.textContent}`);
        const label = header.querySelector('button span')!;
        if (label.scrollWidth > label.clientWidth) issues.push(`clipped ${label.textContent}`);
      }
    });
    return issues;
  });
}

for (const locale of ['it-IT', 'en-US']) {
  test.describe(locale, () => {
    test.use({ locale, expectedErrors: [/status of 404/] });

    test('sort arrows fit the visible columns in both directions', async ({ page }) => {
      await newUser(page, 'sort-arrows');
      const saved = await page.request.put('/api/me/prefs', {
        headers: { 'sec-fetch-site': 'same-origin' },
        data: {
          tracks_columns: [
            'album',
            'rating',
            'plays',
            'last_played',
            'genre',
            'year',
            'added',
            'duration',
            'quality'
          ]
        }
      });
      expect(saved.ok()).toBe(true);
      await page.setViewportSize({ width: 1800, height: 840 });
      await page.goto('/tracks');
      const table = page.getByRole('table', { name: locale === 'it-IT' ? 'Brani' : 'Tracks' });
      await expect(table.getByRole('row').nth(1)).toBeVisible();
      await page.evaluate(() => document.fonts.ready);
      const numeric = table.locator('[role="columnheader"].numeric');
      await expect(numeric).toHaveCount(3);
      await expect.poll(() => clipped(table)).toEqual([]);
      for (const header of await numeric.all()) {
        for (const direction of ['descending', 'ascending']) {
          await header.getByRole('button').click();
          await expect(header).toHaveAttribute('aria-sort', direction);
          await expect.poll(() => clipped(table)).toEqual([]);
        }
      }
      for (const width of [1440, 1280, 1024, 760, 390, 320]) {
        await page.setViewportSize({ width, height: 840 });
        await expect.poll(() => clipped(table)).toEqual([]);
      }
    });
  });
}
