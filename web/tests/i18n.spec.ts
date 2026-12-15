import { checkA11y, expect, test } from './fixtures';

// The language follows the browser until the user picks one: Italian when the browser
// speaks neither Italian nor English.
for (const [browser, lang, heading, title] of [
  ['it-IT', 'it', 'Accedi', 'Accedi – melodico'],
  ['en-US', 'en', 'Sign in', 'Sign in – melodico'],
  ['de-DE', 'it', 'Accedi', 'Accedi – melodico']
]) {
  test.describe(`a browser in ${browser}`, () => {
    test.use({ locale: browser });

    test(`shows the app in ${lang}`, async ({ page }) => {
      await page.goto('/login');
      await expect(page.getByRole('heading', { level: 1, name: heading })).toBeVisible();
      await expect(page).toHaveTitle(title);
      await expect(page.locator('html')).toHaveAttribute('lang', lang);
      await checkA11y(page);
    });
  });
}
