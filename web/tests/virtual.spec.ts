import type { Page } from '@playwright/test';
import { devURL } from './dev';
import { checkA11y, expect, test } from './fixtures';

// The virtual grid with 10,000 synthetic albums and the table with 100,000.
test.use({ baseURL: devURL });

async function open(page: Page): Promise<void> {
  await page.goto('/dev/virtual');
  await expect(page.getByRole('heading', { level: 1, name: 'Virtual lists' })).toBeVisible();
}

test.beforeEach(({ page }) => open(page));

test('the grid and the table render only the rows on screen and pass axe', async ({ page }) => {
  const grid = page.getByRole('list', { name: 'Albums' });
  await expect(grid.getByRole('listitem').first()).toHaveAttribute('aria-setsize', '10000');
  expect(await grid.getByRole('listitem').count()).toBeLessThan(100);
  const table = page.getByRole('table', { name: 'Albums table' });
  await expect(table).toHaveAttribute('aria-rowcount', '100001');
  expect(await table.getByRole('row').count()).toBeLessThan(50);
  await checkA11y(page);
});

test('arrow keys rove the focus through the grid', async ({ page }) => {
  const grid = page.getByRole('list', { name: 'Albums' });
  const focused = grid.locator('[role="listitem"]:focus-within');
  // One tab stop in the grid, on the first item.
  await expect(grid.locator('a[tabindex="0"]')).toHaveCount(1);
  await grid.getByRole('listitem').first().getByRole('link').focus();
  await page.keyboard.press('ArrowRight');
  await expect(focused).toHaveAttribute('aria-posinset', '2');
  await expect(grid.locator('a[tabindex="0"]')).toHaveCount(1);
  const cols = await grid.evaluate(
    (g) => getComputedStyle(g.querySelector('.row')!).gridTemplateColumns.split(' ').length
  );
  await page.keyboard.press('ArrowDown');
  await expect(focused).toHaveAttribute('aria-posinset', String(2 + cols));
  await page.keyboard.press('End');
  await expect(focused).toHaveAttribute('aria-posinset', '10000');
  await page.keyboard.press('Home');
  await expect(focused).toHaveAttribute('aria-posinset', '1');
});

test('the keys go on from an item that took the focus outside the tab stop', async ({ page }) => {
  // Item 7 and row 5 have tabindex -1, as after a click on them.
  const grid = page.getByRole('list', { name: 'Albums' });
  await grid.getByRole('listitem').nth(6).getByRole('link').focus();
  await page.keyboard.press('ArrowRight');
  await expect(grid.locator('[role="listitem"]:focus-within')).toHaveAttribute(
    'aria-posinset',
    '8'
  );
  const table = page.getByRole('table', { name: 'Albums table' });
  await table.locator('[aria-rowindex="6"] a').focus();
  await page.keyboard.press('ArrowDown');
  await expect(table.locator('[aria-rowindex="7"] a')).toBeFocused();
});

test('the letter index jumps to the first album of the letter', async ({ page }) => {
  const index = page.getByRole('navigation', { name: 'Alphabetical index' });
  await expect(index.getByText('Q')).toHaveAttribute('aria-disabled', 'true');
  await index.getByRole('button', { name: 'M' }).click();
  const focused = page
    .getByRole('list', { name: 'Albums' })
    .locator('[role="listitem"]:focus-within');
  await expect(focused.getByRole('link')).toHaveText(/^M/);
  await expect(index.getByRole('button', { name: 'M' })).toHaveAttribute(
    'aria-current',
    'location'
  );
  // The album before it starts with another letter.
  const position = Number(await focused.getAttribute('aria-posinset'));
  await expect(page.locator(`[aria-posinset="${position - 1}"]`).getByRole('link')).not.toHaveText(
    /^M/
  );
});

test('the table keeps its header and moves between rows with the keyboard', async ({ page }) => {
  const table = page.getByRole('table', { name: 'Albums table' });
  // Where the header sits in the table, and how far its rows have scrolled.
  const layout = () =>
    table.evaluate((t) => ({
      header:
        t.querySelector('[role="columnheader"]')!.getBoundingClientRect().top -
        t.getBoundingClientRect().top,
      scrolled: t.querySelector('[role="rowgroup"] + [role="rowgroup"]')!.scrollTop
    }));
  const before = await layout();
  await table.getByRole('row').nth(1).getByRole('link').focus();
  await page.keyboard.press('PageDown');
  await page.keyboard.press('ArrowDown');
  const focused = table.locator('a:focus');
  await expect(focused).toBeVisible();
  const rowIndex = await focused.evaluate((a) =>
    a.closest('[role="row"]')!.getAttribute('aria-rowindex')
  );
  expect(Number(rowIndex)).toBeGreaterThan(5);
  const after = await layout();
  expect(after.scrolled).toBeGreaterThan(0);
  expect(after.header).toBeCloseTo(before.header, 1);
  await page.keyboard.press('End');
  await expect(table.locator('[aria-rowindex="100001"] a')).toBeFocused();
});
