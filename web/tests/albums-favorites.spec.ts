import type { Page } from '@playwright/test';
import { newUser } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { hold, longLibrary } from './long-lists';

test.use({ locale: 'it-IT' });

type Album = { id: number; title: string };
const title = (page: Page, index: number) =>
  page.locator(`[data-index="${index}"]`).getByRole('link').first();
const sort = (page: Page) => page.getByRole('button', { name: /^Ordina:/ });
const toggle = (page: Page) => page.getByRole('menuitemcheckbox', { name: 'Preferiti prima' });

for (const view of ['grid', 'list']) {
  test(`an older favorite leads the filtered ${view}, with focus and order restored after a change`, async ({
    page,
    browserName
  }) => {
    await newUser(page, `heart-${browserName}`);
    const genres = (await (await page.request.get('/api/genres')).json()) as {
      id: number;
      album_count: number;
    }[];
    const genre = genres.find((g) => g.album_count > 1)!;
    const {
      items: [newer, older]
    } = (await (await page.request.get(`/api/albums?genre=${genre.id}`)).json()) as {
      items: Album[];
    };
    const url = `/albums?genre=${genre.id}&view=${view}`;
    await page.goto(url);
    await expect(title(page, 0)).toHaveText(newer.title);
    await sort(page).press('Enter');
    await expect(toggle(page)).toHaveAttribute('aria-checked', 'false');
    await expect(toggle(page)).toHaveCSS('height', '44px');
    await expect(page.getByRole('menuitemradio')).toHaveCount(5);
    await checkA11y(page);
    await page.keyboard.press('End');
    await expect(toggle(page)).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(sort(page)).toHaveAccessibleName('Ordina: Aggiunti di recente, preferiti prima');
    await expect(sort(page)).toBeFocused();
    await expect(title(page, 0)).toHaveText(newer.title);
    const second = title(page, 1);
    await second.focus();
    await page
      .getByRole('button', { name: `Aggiungi ai preferiti ${older.title}`, exact: true })
      .press('Space');
    await expect(title(page, 0)).toHaveText(older.title);
    await expect(second).toHaveText(newer.title);
    await expect(second).toBeFocused();
    await expect(page.getByText(`${older.title} ora è tra i preferiti, in cima.`)).toBeVisible();
    await expect
      .poll(
        async () => (await (await page.request.get('/api/me/prefs')).json()).album_favorites_first
      )
      .toBe(true);
    await page.reload();
    await expect(title(page, 0)).toHaveText(older.title);
    const remove = page.getByRole('button', {
      name: `Togli dai preferiti ${older.title}`,
      exact: true
    });
    if (view === 'grid') {
      await expect(page.getByRole('img', { name: 'Preferito' })).toBeVisible();
      await expect(remove).toHaveCount(0);
    } else await expect(remove).toBeVisible();
    await checkA11y(page);
    await sort(page).click();
    await expect(toggle(page)).toHaveAttribute('aria-checked', 'true');
    await toggle(page).click();
    await expect(title(page, 0)).toHaveText(newer.title);
    await expect(page).toHaveURL(url);
    await sort(page).click();
    await toggle(page).click();
    await expect(title(page, 0)).toHaveText(older.title);
    await title(page, 0).focus();
    await remove.click();
    await expect(title(page, 0)).toHaveText(newer.title);
    await expect(title(page, 0)).toBeFocused();
    await expect(page.getByText(`${older.title} non è più tra i preferiti.`)).toBeVisible();
    await expect(page).toHaveURL(url);
  });
}

test.describe('phone in English', () => {
  test.use({ locale: 'en-US', viewport: { width: 390, height: 844 } });
  test('a listener sees only the five sorts', async ({ page, browserName }) => {
    await newUser(page, `hear-${browserName}`, 'listener');
    await page.goto('/albums');
    await title(page, 0).focus();
    await expect(page.locator('.heart')).toHaveCount(0);
    await page.getByRole('button', { name: 'Sort: Recently added' }).click();
    await expect(page.getByRole('menuitemradio')).toHaveCount(5);
    await expect(page.getByRole('menuitemcheckbox')).toHaveCount(0);
    await checkA11y(page);
  });
  for (const changeLetter of [true, false]) {
    test(
      changeLetter
        ? 'a new letter cancels a jump on a pending page'
        : 'the first page includes favorites and a letter prefers a later nonfavorite',
      async ({ page, browserName }) => {
        await newUser(page, `pages-${browserName}`);
        await longLibrary(page);
        const loads: string[] = [];
        await page.route('**/api/albums?*', async (route) => {
          const params = new URL(route.request().url()).searchParams;
          if (params.get('favorites_first') !== 'true') return route.fallback();
          const last = params.has('cursor');
          loads.push(last ? 'last' : 'first');
          const items = Array.from({ length: last ? 2 : 500 }, (_, i) => {
            const id = (last ? 501 : 1) + i;
            return {
              id,
              title: id === 1 || last ? `Zulu ${id}` : `Album ${id}`,
              favorite: id === 1,
              group_key: String(id).padStart(3, '0'),
              track_count: 1,
              duration_ms: 1000,
              plays: 0
            };
          });
          return route.fulfill({ json: { items, next: last ? null : 'more', total: 502 } });
        });
        const resume = await hold(page, '**/api/albums?*cursor=more*');
        await page.goto('/albums?sort=title');
        await expect(title(page, 0)).toBeVisible();
        await page.locator('.content').evaluate((el) => (el.scrollTop = 1500));
        await expect(page.locator('.bar.compact')).toBeVisible();
        await page.getByRole('button', { name: 'Sort: Title' }).click();
        await page.getByRole('menuitemcheckbox', { name: 'Favorites first' }).click();
        try {
          await expect(
            page.getByRole('button', { name: 'Sort: Title, favorites first' })
          ).toBeFocused();
          await expect(page.locator('.bar.compact')).toBeVisible();
          await expect(title(page, 0)).toHaveText('Zulu 1');
          await expect(title(page, 0)).toBeInViewport({ ratio: 1 });
          await expect(page.getByRole('img', { name: 'Favorite' })).toBeVisible();
          expect(loads).toEqual(['first']);
          await page.getByRole('button', { name: 'Z', exact: true }).click();
          if (changeLetter) {
            await page.getByRole('button', { name: 'A', exact: true }).click();
            await expect(page.locator('[data-index="1"]:focus-within')).toBeVisible();
          }
        } finally {
          resume();
        }
        await expect(page.locator('[aria-setsize="502"]').first()).toBeVisible();
        await expect(
          page.locator(`[data-index="${changeLetter ? 1 : 500}"]:focus-within`)
        ).toBeVisible();
        expect(loads).toEqual(['first', 'last']);
        await checkA11y(page);
      }
    );
  }
});

test.describe('a failed favorite edit', () => {
  test.use({ expectedErrors: [/status of 409/] });
  test('the album moves at once without scrolling and returns on a refusal', async ({
    page,
    browserName
  }) => {
    await newUser(page, `rollback-${browserName}`);
    await longLibrary(page);
    await page.route('**/api/favorites/album/*', (route) =>
      route.fulfill({
        status: 409,
        json: { error: { code: 'conflict', message: 'Try again' } }
      })
    );
    const release = await hold(page, '**/api/favorites/album/*');
    await page.goto('/albums?view=list');
    await sort(page).click();
    await toggle(page).click();
    await expect(sort(page)).toHaveAccessibleName(/preferiti prima/);
    await expect(title(page, 0)).toBeVisible();
    const column = page.locator('.content');
    await column.evaluate((el) => (el.scrollTop = 1800));
    await expect(page.locator('.bar.compact')).toBeVisible();
    const i = await page.locator('[data-index]').evaluateAll((rows) =>
      Number(
        rows
          .find((row) => {
            const top = row.getBoundingClientRect().top;
            return top > innerHeight / 2 && top < innerHeight - 60;
          })!
          .getAttribute('data-index')
      )
    );
    const focus = title(page, i);
    await focus.focus();
    const before = await focus.innerText();
    const after = await title(page, i - 1).innerText();
    const top = await column.evaluate((el) => el.scrollTop);
    try {
      await page
        .getByRole('button', { name: `Aggiungi ai preferiti ${before}`, exact: true })
        .press('Space');
      await expect(focus).toHaveText(after);
      await expect(focus).toBeFocused();
      expect(await column.evaluate((el) => el.scrollTop)).toBe(top);
    } finally {
      release();
    }
    await expect(focus).toHaveText(before);
    await expect(page.getByText('Modifica non salvata. Riprova.')).toBeVisible();
    await expect(focus).toBeFocused();
    expect(await column.evaluate((el) => el.scrollTop)).toBe(top);
    await checkA11y(page);
  });
});

test('restoring the Italian sort label keeps the controls on one line', async ({ page }) => {
  await newUser(page, 'breakpoint');
  await longLibrary(page);
  await page.goto('/albums?genre=1');
  await sort(page).click();
  await toggle(page).click();
  await expect(sort(page)).toHaveAccessibleName(/preferiti prima/);
  const genre = page.getByRole('combobox', { name: /Ambient/ });
  for (const width of [1100, 1101, 1120, 1142, 1161]) {
    await page.setViewportSize({ width, height: 810 });
    await expect
      .poll(async () =>
        Math.abs((await sort(page).boundingBox())!.y - (await genre.boundingBox())!.y)
      )
      .toBeLessThan(2);
  }
});

test('keyboard navigation in Sort starts at the selected order', async ({ page }) => {
  await newUser(page, 'sort-key');
  await page.goto('/albums?sort=year');
  await sort(page).press('Enter');
  await expect(page.getByRole('menuitemradio', { checked: true })).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/sort=plays/);
});

test('a quick End during opening keeps focus on Favorites first', async ({ page }) => {
  await newUser(page, 'sort-end');
  await page.goto('/albums?sort=year');
  await page.addStyleTag({
    content: '.album-sort-menu { animation-play-state: paused !important }'
  });
  await sort(page).press('Enter');
  await expect(page.getByRole('menuitemradio', { checked: true })).toBeFocused();
  await page.keyboard.press('End');
  await expect(toggle(page)).toBeFocused();
  await page.getByRole('menu').evaluate(async (menu) => {
    const motions = menu.getAnimations();
    for (const motion of motions) motion.play();
    await Promise.all(motions.map((motion) => motion.finished));
  });
  await expect(toggle(page)).toBeFocused();
});
