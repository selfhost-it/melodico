import { newUser } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { longLibrary } from './long-lists';

test.use({ locale: 'en-US', viewport: { width: 390, height: 844 } });

test('many genres keep the header height, and All stays within reach', async ({
  page,
  browserName
}) => {
  await newUser(page, `genres-${browserName}`);
  await longLibrary(page);
  const genre = page.getByRole('combobox', { name: /^Genre:/ });
  const bar = page.locator('.list-page > .bar');
  await page.goto('/albums');
  await expect(genre).toBeVisible();
  const height = (await bar.boundingBox())!.height;
  const long = 'Very long genre name from the library';
  const items = Array.from({ length: 40 }, (_, i) => ({
    id: i + 1,
    name: i === 10 ? long : 'Dance ' + i,
    album_count: 52
  }));
  await page.route('**/api/genres', (route) => route.fulfill({ json: items }));
  await page.goto('/albums?genre=11&view=list');
  await expect(genre).toHaveAccessibleName(`Genre: ${long} 52`);
  await expect(genre).toBeInViewport({ ratio: 1 });
  await expect(page.getByRole('table', { name: 'Albums' })).toBeVisible();
  expect((await bar.boundingBox())!.height).toBe(height);
  await genre.press('Enter');
  const all = page.getByRole('option', { name: 'All 624' });
  const selected = page.getByRole('option', { name: long });
  await expect(page.getByRole('option')).toHaveCount(41);
  await expect(all).toBeInViewport({ ratio: 1 });
  await expect(selected).toBeInViewport({ ratio: 1 });
  await expect(all).toHaveCSS('height', '44px');
  await expect(selected).toHaveAttribute('aria-selected', 'true');
  await checkA11y(page);
  await all.click();
  await expect(genre).toBeFocused();
  await expect(page).toHaveURL(/albums\?view=list$/);
  await expect(genre).toHaveAccessibleName('Genre: All');
});

test('a deleted genre drops out of the link even when there are no genres left', async ({
  page,
  browserName
}) => {
  await newUser(page, `genres-${browserName}`);
  await longLibrary(page);
  await page.route('**/api/genres', (route) => route.fulfill({ json: [] }));
  await page.goto('/albums?sort=artist&genre=43&view=grid');
  await expect(page).toHaveURL(/albums\?sort=artist&view=grid$/);
  await expect(page.getByRole('combobox', { name: /^Genre:/ })).toHaveCount(0);
  await expect(
    page.getByRole('list', { name: 'Albums' }).getByRole('listitem').first()
  ).toHaveAttribute('aria-setsize', '624');
});

test('the expanded sidebar leaves room for an active genre and a four-digit count', async ({
  page,
  browserName
}) => {
  await newUser(page, 'width-' + browserName);
  await longLibrary(page);
  await page.route('**/api/genres', (route) =>
    route.fulfill({ json: [{ id: 1, name: 'Rock', album_count: 1200 }] })
  );
  await page.setViewportSize({ width: 1005, height: 810 });
  await page.goto('/albums?genre=1');
  const genre = page.getByRole('combobox', { name: /Genre: Rock/ });
  await expect(genre).toBeVisible();
  await page.getByRole('button', { name: 'Sort: Recently added' }).click();
  await page.getByRole('menuitemcheckbox', { name: 'Favorites first' }).click();
  await expect(page.getByRole('button', { name: /Recently added, favorites first/ })).toBeVisible();
  for (const width of [1005, 1024, 1030, 1101, 1281]) {
    await page.setViewportSize({ width, height: 810 });
    const text = genre.getByText('Rock', { exact: true });
    await expect.poll(() => text.evaluate((el) => el.clientWidth >= el.scrollWidth)).toBe(true);
    await expect(genre).toBeInViewport({ ratio: 1 });
  }
});

test('confirming the current genre returns to the first album, Escape leaves the scroll alone', async ({
  page,
  browserName
}) => {
  await newUser(page, 'repeat-' + browserName);
  await longLibrary(page);
  const genre = page.getByRole('combobox', { name: /^Genre:/ });
  const scroller = page.locator('.content');
  for (const filter of ['', '?genre=1']) {
    await page.goto('/albums' + filter);
    await expect(page.locator('[data-index="0"]')).toBeVisible();
    await scroller.evaluate((el) => (el.scrollTop = 1500));
    await expect(page.locator('.bar.compact')).toBeVisible();
    await genre.press('Enter');
    await page.keyboard.press('Escape');
    await expect(genre).toBeFocused();
    expect(await scroller.evaluate((el) => el.scrollTop)).toBe(1500);
    await genre.press('Enter');
    const chosen = page.getByRole('option', { selected: true });
    await expect(chosen).toBeVisible();
    if (filter) await chosen.click();
    else await page.keyboard.press('Enter');
    await expect(genre).toBeFocused();
    await expect(page.locator('[data-index="0"]')).toBeInViewport();
    await expect(genre).toHaveAccessibleName(filter ? 'Genre: Ambient 52' : 'Genre: All');
  }
});
