import type { Page } from '@playwright/test';
import {
  bookView,
  filters,
  grid,
  library,
  setProgress,
  startList,
  titles
} from './audiobook-fixtures';
import { checkA11y, expect, test } from './fixtures';
import { hold } from './long-lists';

test.use(bookView);

async function openMenu(page: Page, title: string) {
  const card = grid(page).getByRole('article').filter({ hasText: title });
  await card.getByRole('link', { name: title, exact: true }).focus();
  const button = card.getByRole('button', { name: 'Altre azioni per ' + title });
  await button.click();
  await expect(page.getByRole('menu', { name: 'Azioni per ' + title })).toBeVisible();
  return button;
}

test('the card and row menus change listening status and preserve keyboard focus', async ({
  page,
  browserName
}) => {
  const items = await startList(page, browserName);
  await page.goto('/audiobooks');
  const title = 'The Lighthouse';
  const trigger = await openMenu(page, title);
  // Measure the whole item, including the padding around its 44 px content.
  await expect(page.getByRole('menuitem').first()).toHaveJSProperty('offsetHeight', 56);
  await checkA11y(page);
  await page.keyboard.press('Escape');
  await expect(trigger).toBeFocused();
  await trigger.press('Enter');
  await page.getByRole('menuitem', { name: 'Segna come finito' }).click();
  await expect(filters(page).getByRole('button', { name: /Finiti\s*1/ })).toBeVisible();
  await expect(grid(page).locator('.finished')).toHaveText('Finito');
  await openMenu(page, title);
  await page.getByRole('menuitem', { name: 'Segna come da iniziare' }).click();
  await expect(filters(page).getByRole('button', { name: /Da iniziare\s*3/ })).toBeVisible();
  await grid(page)
    .getByRole('button', { name: 'Inizia ' + title })
    .click();
  await expect(grid(page).getByRole('button', { name: 'Metti in pausa ' + title })).toBeVisible();
  await page.getByRole('button', { name: 'Vista a elenco' }).click();
  await page.getByRole('table').getByRole('link', { name: title }).click({ button: 'right' });
  const id = items.find((b) => b.title === title)!.id;
  const cleared = page.waitForResponse(
    (r) => r.request().method() === 'DELETE' && r.url().endsWith('/audiobooks/' + id + '/progress')
  );
  await page.getByRole('menuitem', { name: "Azzera l'avanzamento" }).click();
  expect((await cleared).status()).toBe(204);
  await expect(page.locator('.topbar')).not.toContainText(title);
  await expect(filters(page).getByRole('button', { name: /Da iniziare\s*3/ })).toBeVisible();
  await page.reload();
  await expect(filters(page).getByRole('button', { name: /Da iniziare\s*3/ })).toBeVisible();
});

async function twoInProgress(page: Page, browser: string, view: 'grid' | 'list') {
  const books = await startList(page, browser);
  const id = books.find((book) => book.title === 'Crossing')!.id;
  await setProgress(page, id, 1000);
  await page.goto('/audiobooks?view=' + view);
  const main = page.getByRole('main');
  return [main.locator('[data-index="0"]'), main.locator('[data-index="1"]')] as const;
}

for (const control of ['grid menu', 'list title', 'list play button']) {
  test(`focus follows a finished book to its new position from the ${control}`, async ({
    page,
    browserName
  }) => {
    const view = control === 'grid menu' ? 'grid' : 'list';
    const [first, second] = await twoInProgress(page, browserName, view);
    const link = titles(first);
    const title = await link.innerText();
    await link.focus();
    const name = 'Altre azioni per ' + title;
    if (view === 'grid') await first.getByRole('button', { name }).press('Enter');
    else {
      if (control === 'list play button') {
        await page.keyboard.press('Tab');
        await expect(first.getByRole('link', { name: 'Ada North' })).toBeFocused();
        await page.keyboard.press('Tab');
        await expect(first.getByRole('button')).toBeFocused();
      }
      await page.keyboard.press('Shift+F10');
    }
    await page.getByRole('menuitem', { name: 'Segna come finito' }).press('Enter');
    await expect(titles(second)).toHaveText(title);
    if (view === 'grid') await expect(second.getByRole('button', { name })).toBeFocused();
    else {
      await expect(second.getByRole('button')).toHaveCount(1);
      await expect(
        control === 'list play button'
          ? second.getByRole('button')
          : second.getByRole('link', { name: title, exact: true })
      ).toBeFocused();
    }
  });
}

test('focus follows the next card when the grid reorders after ArrowRight', async ({
  page,
  browserName
}) => {
  const [first, second] = await twoInProgress(page, browserName, 'grid');
  const next = await titles(second).innerText();
  const trigger = await openMenu(page, await titles(first).innerText());
  // The PUT response updates the cached order before the catalogue GET completes.
  const url = '**/api/audiobooks/*/progress';
  const release = await hold(page, url);
  const saving = page.waitForRequest(url);
  await page.getByRole('menuitem', { name: 'Segna come finito' }).press('Enter');
  await saving;
  await expect(trigger).toBeFocused();
  await page.keyboard.press('ArrowRight');
  await expect(second.getByRole('button', { name: 'Riprendi ' + next })).toBeFocused();
  release();
  await expect(titles(first)).toHaveText(next);
  await expect(first.getByRole('button', { name: 'Riprendi ' + next })).toBeFocused();
});

for (const destination of ['another card', 'another menu']) {
  test(`a delayed catalogue refresh leaves focus on ${destination}`, async ({
    page,
    browserName
  }) => {
    await startList(page, browserName);
    await page.goto('/audiobooks?sort=title');
    await openMenu(page, 'The Lighthouse');
    const url = '**/api/audiobooks?*';
    const release = await hold(page, url);
    const refreshing = page.waitForRequest(url);
    await page.getByRole('menuitem', { name: "Azzera l'avanzamento" }).press('Enter');
    await refreshing;
    await expect(page.getByRole('menu')).toHaveCount(0);
    const other = grid(page).getByRole('link', { name: 'Crossing' });
    await other.focus();
    if (destination === 'another menu') await other.press('Shift+F10');
    const target = destination === 'another menu' ? page.getByRole('menuitem').first() : other;
    if (destination === 'another menu') await target.focus();
    await expect(target).toBeFocused();
    release();
    await expect(
      page.locator('.filters button').filter({ hasText: /Da iniziare\s*3/ })
    ).toBeVisible();
    await expect(target).toBeFocused();
  });
}

test('the primary menu action pauses the playing book and then offers resume', async ({
  page,
  browserName
}) => {
  await startList(page, browserName);
  await page.goto('/audiobooks');
  const title = 'The Lighthouse';
  await grid(page)
    .getByRole('button', { name: 'Riprendi ' + title })
    .click();
  await expect(grid(page).getByRole('button', { name: 'Metti in pausa ' + title })).toBeVisible();
  await openMenu(page, title);
  await page.getByRole('menuitem', { name: 'Metti in pausa ' + title }).click();
  await expect(grid(page).getByRole('button', { name: 'Riprendi ' + title })).toBeVisible();
  await openMenu(page, title);
  await expect(page.getByRole('menuitem').first()).toHaveText('Riprendi');
});

test('the favorite persists and the download is an attachment', async ({ page, browserName }) => {
  const books = await startList(page, browserName);
  const title = 'Crossing';
  const book = books.find((book) => book.title === title)!;
  await page.goto('/audiobooks');
  await grid(page).getByRole('link', { name: title }).focus();
  await page.getByRole('button', { name: 'Aggiungi ai preferiti ' + title }).click();
  await expect
    .poll(async () => (await library(page)).find((b) => b.id === book.id)?.favorite)
    .toBe(true);
  await page.reload();
  await grid(page).getByRole('link', { name: title }).focus();
  await expect(page.getByRole('button', { name: 'Togli dai preferiti ' + title })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  await openMenu(page, title);
  const response = await page.request.get('/api/audiobooks/' + book.id + '/download');
  expect(response.headers()['content-disposition']).toContain(
    'attachment; filename="Ada North - Crossing.zip"'
  );
  const download = page.waitForEvent('download');
  await page.getByRole('menuitem', { name: 'Scarica' }).click();
  expect((await download).suggestedFilename()).toBe('Ada North - Crossing.zip');
});

test('a listener can reset progress but cannot download or add a favorite', async ({
  page,
  browserName
}) => {
  await startList(page, browserName, 'listener');
  await page.goto('/audiobooks');
  await openMenu(page, 'The Lighthouse');
  await expect(page.getByRole('menuitem', { name: 'Scarica' })).toHaveCount(0);
  await expect(page.getByRole('menuitem', { name: "Azzera l'avanzamento" })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(grid(page).getByRole('button', { name: /preferiti/ })).toHaveCount(0);
  await checkA11y(page);
});
