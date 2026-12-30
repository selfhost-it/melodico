import { newUser } from './accounts';
import { checkA11y, expect, signIn, test } from './fixtures';

// The shell keeps the player and heading above page controls, but a virtual table
// has its own scroll area and should still use the full height of its rows.
test.use({ locale: 'it-IT', viewport: { width: 1440, height: 900 }, reducedMotion: 'reduce' });

test('Back restores the scroll position and Tab keeps controls below the pinned title', async ({
  page
}) => {
  await signIn(page);
  await page.setViewportSize({ width: 1024, height: 620 });
  await page.goto('/settings/configuration');
  const backup = page.getByRole('region', { name: 'Backup' });
  await expect(backup).toBeVisible();
  await page.evaluate(() => window.scrollTo(0, 600));
  const heading = page.getByRole('heading', { name: 'Impostazioni', level: 1 });
  await expect(heading).toHaveCSS('font-size', '22px');
  await page.getByRole('link', { name: 'Brani', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'Brani', level: 1 })).toBeVisible();
  await page.goBack();
  await expect(heading).toBeFocused();
  expect(await page.evaluate(() => window.scrollY)).toBe(600);

  const copies = backup.getByLabel('Copie da tenere');
  const save = backup.getByRole('button', { name: 'Salva' });
  await copies.focus();
  await page.keyboard.press('Tab');
  await expect(save).toBeFocused();
  // Scroll the previous field just under the pinned title before going back to it.
  await copies.evaluate((el) => window.scrollBy(0, el.getBoundingClientRect().top - 85));
  await page.keyboard.press('Shift+Tab');
  await expect(copies).toBeFocused();
  const top = (await heading.boundingBox())!;
  await expect
    .poll(async () => (await copies.boundingBox())!.y)
    .toBeGreaterThanOrEqual(top.y + top.height - 1);
  await checkA11y(page);
});

for (const [width, height] of [
  [1440, 900],
  [390, 520],
  [667, 375]
]) {
  test(`the Tracks table fits and its keys reach the first visible row at ${width}×${height}`, async ({
    page
  }) => {
    await page.setViewportSize({ width, height });
    await signIn(page);
    await page.goto('/tracks');
    const table = page.getByRole('table', { name: 'Brani' });
    const first = table.locator('[data-index="0"] [tabindex="0"]').first();
    await expect(first).toBeVisible();
    await page.evaluate(() => window.scrollTo(0, document.body.scrollHeight));
    const title = page.getByRole('heading', { name: 'Brani', level: 1 });
    await expect(title).toHaveCSS('font-size', '22px');
    const top = (await title.boundingBox())!;
    expect((await table.boundingBox())!.y).toBeGreaterThanOrEqual(top.y + top.height - 1);
    await expect(table).toBeInViewport({ ratio: 1 });

    await first.focus();
    await page.keyboard.press('End');
    const row = table.locator('[data-index]:focus-within');
    const last = Number(await table.getAttribute('aria-rowcount')) - 2;
    await expect(row).toHaveAttribute('data-index', String(last));
    const scroller = table.locator('.scroller');
    const pageRows = Math.floor(
      (await scroller.boundingBox())!.height / (await row.boundingBox())!.height
    );
    for (const [key, index] of [
      ['PageUp', last - pageRows],
      ['ArrowUp', last - pageRows - 1]
    ] as const) {
      await page.keyboard.press(key);
      await expect(row).toHaveAttribute('data-index', String(index));
      await expect(row).toBeInViewport({ ratio: 0.99 });
      expect((await row.boundingBox())!.y).toBeCloseTo((await scroller.boundingBox())!.y, 0);
    }
    await checkA11y(page);
  });
}

test('the preferences title stays compact after crossing the threshold once', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 520 });
  // The shared admin accumulates hundreds of sessions during the suite. Give axe a stable device list.
  await newUser(page, 'profile-title', 'admin');
  await page.goto('/settings/preferences');
  const title = page.getByRole('heading', { level: 1, name: 'Impostazioni' });
  await expect(title).toBeVisible();
  await page.evaluate(() => document.fonts.ready);
  expect((await title.boundingBox())!.height).toBeGreaterThan(40);
  const changes = await title.evaluate(async (el) => {
    const topbar = document.querySelector('header.topbar')!;
    const start = el.getBoundingClientRect().top - topbar.getBoundingClientRect().bottom + 4;
    window.scrollBy(0, start);
    const positions = new Set<number>();
    for (let frame = 0; frame < 20; frame++) {
      await new Promise((resolve) => requestAnimationFrame(resolve));
      positions.add(window.scrollY);
    }
    return positions.size;
  });
  expect(changes).toBe(1);
  await expect(title).toHaveCSS('font-size', '22px');
  await checkA11y(page);
});
