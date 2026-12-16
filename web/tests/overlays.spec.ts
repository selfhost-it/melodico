import { devURL } from './dev';
import { checkA11y, expect, test } from './fixtures';

// Menus, dialogs, popovers, tooltips and toasts, from the keyboard.
test.use({ baseURL: devURL });

test.beforeEach(async ({ page }) => {
  await page.goto('/dev/components');
  await expect(page.getByRole('heading', { level: 1, name: 'Components' })).toBeVisible();
});

test('the dropdown menu opens, picks with Enter and announces a toast', async ({ page }) => {
  const trigger = page.getByRole('button', { name: 'Track actions' });
  await trigger.focus();
  await page.keyboard.press('Enter');
  const menu = page.getByRole('menu');
  await expect(menu).toBeVisible();
  await expect(menu.getByRole('menuitem', { name: 'Play next' })).toBeFocused();
  await expect(menu.getByRole('menuitem', { name: 'Remove from library' })).toHaveAttribute(
    'aria-disabled',
    'true'
  );
  await checkA11y(page);
  await page.keyboard.press('Enter');
  await expect(menu).toBeHidden();
  await expect(trigger).toBeFocused();
  // The toast is in the live region, and the keyboard dismisses it.
  const status = page.getByRole('status').filter({ hasText: 'Playing next: Undertow' });
  await expect(status).toBeVisible();
  await page.getByRole('button', { name: 'Dismiss' }).focus();
  await page.keyboard.press('Enter');
  await expect(status).toBeHidden();
});

test('the cover menu of a playlist offers the collage and an upload', async ({ page }) => {
  const trigger = page.getByRole('button', { name: 'Cover' });
  await trigger.focus();
  await page.keyboard.press('Enter');
  const menu = page.getByRole('menu');
  await expect(menu.getByRole('menuitem', { name: 'Collage' })).toBeFocused();
  await expect(menu.getByRole('menuitem', { name: 'Upload' })).toBeVisible();
  await checkA11y(page);
  await page.keyboard.press('Escape');
  await expect(menu).toBeHidden();
  await expect(trigger).toBeFocused();
  await expect(page.locator('input[type="file"]')).toHaveAttribute(
    'accept',
    'image/jpeg,image/png,image/webp'
  );
});

test('the context menu opens with Shift+F10 and closes with Escape', async ({ page }) => {
  await page.getByRole('button', { name: 'Undertow' }).focus();
  await page.keyboard.press('Shift+F10');
  const menu = page.getByRole('menu');
  await expect(menu).toBeVisible();
  await page.keyboard.press('ArrowDown');
  await expect(menu.locator('[role="menuitem"]:focus')).toHaveCount(1);
  await page.keyboard.press('Escape');
  await expect(menu).toBeHidden();
});

test('the context menu opens with a right click', async ({ page }) => {
  await page.getByText('Right click, or Shift+F10').click({ button: 'right' });
  await expect(page.getByRole('menu')).toBeVisible();
});

test('the dialog traps the focus and gives it back on Escape', async ({ page }) => {
  const trigger = page.getByRole('button', { name: 'Open dialog' });
  await trigger.focus();
  await page.keyboard.press('Enter');
  const dialog = page.getByRole('dialog', { name: 'Create a user' });
  await expect(dialog).toBeVisible();
  await checkA11y(page);
  for (let i = 0; i < 5; i++) {
    await page.keyboard.press('Tab');
    expect(await dialog.evaluate((d) => d.contains(document.activeElement))).toBe(true);
  }
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
  await expect(trigger).toBeFocused();
});

test('the popover opens with Enter and closes with Escape', async ({ page }) => {
  await page.getByRole('button', { name: 'Open popover' }).focus();
  await page.keyboard.press('Enter');
  const text = page.getByText('Last scan: today at 09:42');
  await expect(text).toBeVisible();
  await checkA11y(page);
  await page.keyboard.press('Escape');
  await expect(text).toBeHidden();
});

test('the tooltip shows on keyboard focus', async ({ page }) => {
  // The fonts first: they change the height of the page, and the tooltip closes when the page scrolls.
  await page.evaluate(() => document.fonts.ready);
  // Tab, not focus(): the tooltip ignores focus that is not visible, such as after a click.
  await page.getByRole('button', { name: 'Open popover' }).focus();
  await page.keyboard.press('Tab');
  const trigger = page.getByRole('button', { name: 'Hover or focus me' });
  await expect(trigger).toBeFocused();
  await expect(page.getByRole('tooltip')).toHaveText('Scan the library now');
  await expect(trigger).toHaveAccessibleDescription('Scan the library now');
  await page.keyboard.press('Escape');
  await expect(page.getByRole('tooltip')).toBeHidden();
});
