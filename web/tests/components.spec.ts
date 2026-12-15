import { devURL } from './dev';
import { checkA11y, expect, test } from './fixtures';

// The components on their development page: axe, focus rings and the keyboard.
test.use({ baseURL: devURL });

test.beforeEach(async ({ page }) => {
  await page.goto('/dev/components');
  await expect(page.getByRole('heading', { level: 1, name: 'Components' })).toBeVisible();
});

test('the components page passes axe with every accent', async ({ page }) => {
  for (const accent of ['lime', 'orange', 'periwinkle', 'teal']) {
    await page.getByRole('button', { name: accent }).click();
    await expect(page.locator('html')).toHaveAttribute('data-accent', accent);
    await checkA11y(page);
  }
});

test('every control the Tab key reaches shows a focus ring', async ({ page }) => {
  const missing: string[] = [];
  let reached = 0;
  for (let i = 0; i < 120; i++) {
    await page.keyboard.press('Tab');
    const focus = await page.evaluate(() => {
      const el = document.activeElement as HTMLElement | null;
      if (!el || el === document.body) return null;
      // A field can draw the ring around itself and its input (data-focus-ring).
      const ring = el.closest<HTMLElement>('[data-focus-ring]') ?? el;
      const style = getComputedStyle(ring);
      const visible = style.outlineStyle !== 'none' && parseFloat(style.outlineWidth) >= 2;
      return {
        name: el.getAttribute('aria-label') ?? el.textContent?.trim() ?? el.tagName,
        visible
      };
    });
    if (!focus) break;
    reached++;
    if (!focus.visible) missing.push(focus.name);
    // Tooltips and popovers that open on focus stay out of the way of the next Tab.
    await page.keyboard.press('Escape');
  }
  expect(reached).toBeGreaterThan(30);
  expect(missing).toEqual([]);
});

test('stars, heart and chips work from the keyboard', async ({ page }) => {
  const four = page.getByRole('button', { name: '4 stars', exact: true });
  await four.focus();
  await page.keyboard.press('Enter');
  await expect(four).toHaveAttribute('aria-pressed', 'true');
  await expect(page.getByText('Rating: 4')).toBeVisible();
  // The current value again clears the rating.
  await page.keyboard.press('Space');
  await expect(page.getByText('Rating: 0')).toBeVisible();

  const heart = page.getByRole('button', { name: 'Favorite' });
  await heart.focus();
  await page.keyboard.press('Space');
  await expect(heart).toHaveAttribute('aria-pressed', 'true');

  const rock = page.getByRole('button', { name: /^Rock/ });
  await rock.focus();
  await page.keyboard.press('Enter');
  await expect(rock).toHaveAttribute('aria-pressed', 'true');
  await expect(page.getByRole('button', { name: /^All/ })).toHaveAttribute('aria-pressed', 'false');
});

test('switch, slider and tabs work from the keyboard', async ({ page }) => {
  const download = page.getByRole('switch', { name: 'Download' });
  await download.focus();
  await page.keyboard.press('Space');
  await expect(download).toHaveAttribute('aria-checked', 'false');
  await expect(page.getByRole('switch', { name: 'Administrator' })).toBeDisabled();

  const volume = page.getByRole('slider', { name: 'Volume' });
  await volume.focus();
  await page.keyboard.press('ArrowRight');
  await expect(volume).toHaveAttribute('aria-valuenow', '71');
  await expect(volume).toHaveAttribute('aria-valuetext', '71%');
  await page.keyboard.press('Home');
  await expect(volume).toHaveAttribute('aria-valuenow', '0');
  await page.keyboard.press('End');
  await expect(volume).toHaveAttribute('aria-valuenow', '100');
  await page.keyboard.press('ArrowLeft');
  await expect(volume).toHaveAttribute('aria-valuenow', '99');

  await page.getByRole('tab', { name: 'Listening' }).focus();
  await page.keyboard.press('ArrowRight');
  await expect(page.getByRole('tab', { name: 'Finished' })).toHaveAttribute(
    'aria-selected',
    'true'
  );
  await expect(page.getByRole('tabpanel')).toHaveText('Panel: finished');
});

test('select, text field and search field work from the keyboard', async ({ page }) => {
  const sort = page.getByRole('combobox', { name: 'Sort: Recently added' });
  await sort.focus();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('listbox')).toBeVisible();
  await checkA11y(page);
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Enter');
  await expect(page.getByRole('combobox', { name: 'Sort: Title' })).toBeFocused();

  const email = page.getByRole('textbox', { name: 'Email (optional)' });
  await expect(email).toHaveAccessibleDescription('Shown on your profile only.');
  await email.fill('not-an-email');
  await expect(email).toHaveAttribute('aria-invalid', 'true');
  await expect(email).toHaveAccessibleDescription('Write a valid email address.');

  const search = page.getByRole('searchbox', { name: 'Search the library' });
  await search.focus();
  await page.keyboard.type('neon');
  await expect(search).toHaveValue('neon');
});
