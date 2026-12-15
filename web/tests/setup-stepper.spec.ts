import type { Page } from '@playwright/test';
import { checkA11y, expect, test } from './fixtures';
import { create, creates, fillAdmin, start, toAdmin, waiting } from './setup-steps';

// The bar of the steps of the setup: on a phone it fits the screen and its buttons have a
// name; on a desktop each title keeps its distance from the line after it, as in the design.
// The welcome fits a phone too, and the heading takes the focus without a ring.
test.use({ locale: 'it-IT' });

const bar = (page: Page) => page.getByRole('navigation', { name: 'Passi della configurazione' });

/** The boxes of the circles, the titles and the lines of the bar, left to right. */
async function boxes(page: Page) {
  return bar(page).evaluate((nav) => {
    const all = (selector: string) =>
      [...nav.querySelectorAll(selector)].map((element) => {
        const { left, right } = element.getBoundingClientRect();
        return { left, right };
      });
    return { dots: all('.dot'), titles: all('.title'), lines: all('.line') };
  });
}

test.describe('on a phone', () => {
  test.use({ viewport: { width: 390, height: 844 } });

  test('the welcome fits the screen', async ({ page }) => {
    await waiting(page);
    await page.goto('/setup');
    const heading = page.getByRole('heading', { level: 1, name: 'Benvenuto in melodico' });
    await expect(heading).toBeVisible();
    await page.evaluate(() => document.fonts.ready);
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(
      390
    );
    await checkA11y(page);
  });

  test('the bar fits the screen, and each step has a name', async ({ page }) => {
    await waiting(page);
    await creates(page);
    const check = async (step: string) => {
      await expect(bar(page).getByRole('button', { name: step })).toHaveAttribute(
        'aria-current',
        'step'
      );
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(
        390
      );
      const { dots } = await boxes(page);
      for (let i = 1; i < dots.length; i++) expect(dots[i].left).toBeGreaterThan(dots[i - 1].right);
      await checkA11y(page);
    };
    await start(page);
    await check('Cartelle');
    await expect(bar(page).getByRole('button', { name: 'Benvenuto, completato' })).toBeVisible();
    await page.getByRole('button', { name: 'Continua' }).click();
    await check('Amministratore');
    await fillAdmin(page);
    await create(page);
    await check('Fine');
  });
});

test('the heading of a step takes the focus without a ring', async ({ page }) => {
  await waiting(page);
  // Enter in the code field: the keyboard moves on, so the browsers match :focus-visible.
  await start(page);
  const heading = page.getByRole('heading', { level: 1, name: 'Dove sono i tuoi file?' });
  await expect(heading).toBeFocused();
  await expect(heading).toHaveCSS('outline-style', 'none');
});

test('on a desktop each title keeps its distance from the line', async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await waiting(page);
  await toAdmin(page);
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Crea l’amministratore');
  // The fonts change the widths once they load.
  await page.evaluate(() => document.fonts.ready);
  const { titles, lines } = await boxes(page);
  expect(lines).toHaveLength(3);
  for (const [i, line] of lines.entries()) {
    expect(line.left - titles[i].right).toBeGreaterThanOrEqual(8);
  }
});
