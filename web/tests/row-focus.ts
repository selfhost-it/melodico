import type { Locator, Page } from '@playwright/test';
import { checkA11y, expect } from './fixtures';

/**
 * Removes the three rows of `panel` that have a button, from the keyboard: the one in the middle, the last,
 * then the only one left. The focus goes to the next row, to the one before and to the title. `confirm`
 * answers the question that a button may ask first.
 */
export async function removesInTurn(
  page: Page,
  panel: Locator,
  confirm?: (name: string) => Promise<void>
): Promise<void> {
  const buttons = panel.getByRole('listitem').getByRole('button');
  await expect(buttons).toHaveCount(3);
  const names = await buttons.evaluateAll((all) => all.map((b) => b.getAttribute('aria-label')!));
  const button = (name: string) => panel.getByRole('button', { name, exact: true });
  for (const [name, next] of [
    [names[1], button(names[2])],
    [names[2], button(names[0])],
    [names[0], panel.getByRole('heading').first()]
  ] as const) {
    await button(name).focus();
    await page.keyboard.press('Enter');
    await confirm?.(name);
    await expect(button(name)).toHaveCount(0);
    await expect(next).toBeFocused();
    // Nor does a dialog that ends after its row take it away.
    await page.waitForTimeout(500);
    await expect(next).toBeFocused();
  }
  await checkA11y(page);
}
