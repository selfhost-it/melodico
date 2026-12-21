import { mute, newUser } from './accounts';
import { checkA11y, expect, test } from './fixtures';

test.use({ locale: 'it-IT', viewport: { width: 1440, height: 900 } });

test('the compact bar shares playback and returns keyboard focus when hidden', async ({
  page,
  browserName
}) => {
  await newUser(page, 'author-bar');
  await mute(page, browserName === 'firefox');
  await page.goto('/authors/1');
  const hero = page.getByRole('region', { name: 'Autore', exact: true });
  await expect(hero).toBeVisible();
  const bar = page.locator('.detail-bar');
  await expect(bar).toHaveAttribute('inert', '');
  await expect(bar.getByRole('button')).toHaveCount(0);
  const position = async (distance: number) =>
    hero.evaluate((el, distance) => {
      const edge = document.querySelector('.topbar')!.getBoundingClientRect().bottom;
      window.scrollBy(0, el.getBoundingClientRect().bottom - edge - distance);
    }, distance);
  await position(70);
  await expect(bar).toBeVisible();
  await expect(bar).toHaveCSS('height', '64px');
  await expect(bar.locator('.text')).toHaveAttribute('aria-hidden', 'true');
  await expect(bar).toContainText('Ada North');
  await expect(bar).toContainText('3 libri');
  await position(95);
  await expect(bar).not.toHaveAttribute('inert', '');
  await expect(page.getByRole('heading', { level: 1 })).toHaveCount(1);
  await checkA11y(page);
  await bar.getByRole('button', { name: 'Inizia · Crossing' }).click();
  const pause = bar.getByRole('button', { name: 'Pausa · Crossing' });
  await pause.click();
  const resume = bar.getByRole('button', { name: 'Riprendi · Crossing' });
  await resume.focus();
  await position(115);
  await expect(bar).toBeHidden();
  await expect(hero.getByRole('button', { name: 'Riprendi · Crossing' })).toBeFocused();
});

test('the author bar fits phones and respects reduced motion', async ({ page }) => {
  await newUser(page, 'author-narrow', 'admin');
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto('/authors/1');
  const bar = page.locator('.detail-bar');
  await expect(page.getByRole('heading', { name: 'Ada North' })).toBeVisible();
  await page.evaluate(() => window.scrollTo(0, 800));
  await expect(bar).toBeVisible();
  await expect(bar).toHaveCSS('transition-duration', '0s');
  await expect(bar.getByRole('button', { name: 'Inizia · Crossing' })).toBeVisible();
  await expect(bar.getByRole('button', { name: 'Altre azioni per Ada North' })).toBeVisible();
  for (const width of [390, 320]) {
    await page.setViewportSize({ width, height: 844 });
    await expect.poll(() => bar.evaluate((el) => el.scrollWidth - el.clientWidth)).toBe(0);
    await expect
      .poll(() => page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth))
      .toBeLessThanOrEqual(0);
  }
  await checkA11y(page);
  await page.evaluate(() => window.scrollTo(0, 0));
  await expect(bar).toBeHidden();
});
