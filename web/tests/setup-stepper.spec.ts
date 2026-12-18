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

// The hint next to a disabled submit button used to push its label outside the button.
for (const locale of ['it-IT', 'en-US']) {
  test.describe(`admin step in ${locale}`, () => {
    test.use({ locale, viewport: { width: 390, height: 844 } });

    test('the footer fits a phone before and after filling the form', async ({ page }) => {
      const en = locale === 'en-US';
      await waiting(page);
      await creates(page);
      await page.goto('/setup');
      const code = page.getByLabel(en ? 'Setup code' : 'Codice di setup');
      await code.fill('ABCD-EFGH');
      await code.press('Enter');
      await page.getByRole('button', { name: en ? 'Continue' : 'Continua' }).click();
      const hint = page.getByText(en ? 'Meet the requirements.' : 'Completa i requisiti.');
      const submit = page.getByRole('button', {
        name: en ? 'Create the account' : 'Crea l’account'
      });
      const back = page.getByRole('button', { name: en ? 'Back' : 'Indietro' });

      async function checkFooter() {
        await page.evaluate(() => document.fonts.ready);
        for (const width of [320, 360, 390]) {
          await page.setViewportSize({ width, height: 844 });
          expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(width);
          for (const button of [back, submit]) {
            const fits = await button.evaluate((element) => {
              const range = document.createRange();
              range.selectNodeContents(element);
              const label = range.getBoundingClientRect();
              const box = element.getBoundingClientRect();
              return (
                label.top >= box.top &&
                label.bottom <= box.bottom &&
                label.left >= box.left &&
                label.right <= box.right
              );
            });
            expect(fits).toBe(true);
          }
        }
      }

      await expect(hint).toBeVisible();
      await expect(submit).toBeDisabled();
      await checkFooter();
      await checkA11y(page);
      await page.getByLabel(en ? 'Username' : 'Nome utente').fill('giulia');
      await page.getByLabel('Password', { exact: true }).fill('notte-di-vinile');
      await page
        .getByLabel(en ? 'Repeat the password' : 'Ripeti la password')
        .fill('notte-di-vinile');
      await expect(hint).toBeHidden();
      await expect(submit).toBeEnabled();
      await checkFooter();
      await back.focus();
      await page.keyboard.press('Tab');
      await expect(submit).toBeFocused();
      await page.keyboard.press('Enter');
      await expect(page.getByRole('heading', { level: 1 })).toHaveText(
        en ? 'All set' : 'Tutto pronto'
      );
    });
  });
}
