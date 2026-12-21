import type { Page } from '@playwright/test';
import type { Audiobook } from '../src/lib/audiobooks/types';
import { checkA11y, expect, signIn, test } from './fixtures';

test.use({ locale: 'it-IT', viewport: { width: 1440, height: 900 } });

async function crossing(page: Page) {
  await signIn(page);
  const books: Audiobook[] = (await (await page.request.get('/api/audiobooks')).json()).items;
  return books.find((book) => book.title === 'Crossing')!;
}

async function opened(page: Page, id: number) {
  await expect(page).toHaveURL(new RegExp('/authors/' + id + '$'));
  await expect(page.getByRole('heading', { level: 1, name: 'Ada North' })).toBeFocused();
}

test('the card, table and menu lead to the credited author', async ({ page }) => {
  const book = await crossing(page);
  const [id] = book.author_ids;
  await page.goto('/audiobooks?sort=title');
  const card = page.getByRole('article').filter({ hasText: 'Crossing' });
  await card.getByRole('link', { name: 'Ada North' }).click();
  await opened(page, id);
  await page.goBack();
  await card.getByRole('link', { name: 'Crossing' }).focus();
  await card.getByRole('button', { name: 'Altre azioni per Crossing' }).click();
  const target = page.getByRole('menuitem', { name: 'Vai all’autore' });
  await expect(target).toBeVisible();
  await checkA11y(page);
  await target.press('Enter');
  await opened(page, id);
  await page.goto('/audiobooks?view=list');
  const row = page.getByRole('row').filter({ hasText: 'Crossing' });
  const credit = row.getByRole('link', { name: 'Ada North' });
  await expect(credit).toBeVisible();
  await checkA11y(page);
  await credit.click();
  await opened(page, id);
});

test('the book header, other books heading and compact menu share the first author', async ({
  page
}) => {
  const book = await crossing(page);
  const [id] = book.author_ids;
  await page.goto('/audiobooks/' + book.id);
  const header = page.getByRole('region', { name: 'Audiolibro', exact: true });
  await header.getByRole('link', { name: 'Ada North' }).click();
  await opened(page, id);
  await page.goBack();
  await page.getByRole('link', { name: 'Altri libri di Ada North' }).click();
  await opened(page, id);
  await page.goBack();
  const bar = page.locator('.detail-bar');
  await expect(header).toBeVisible();
  await page.evaluate(() => window.scrollTo(0, document.documentElement.scrollHeight));
  // During the slide WebKit can scroll the sticky control back to its original position.
  await expect(bar).toHaveCSS('transform', 'none');
  await bar.getByRole('button', { name: 'Altre azioni per Crossing' }).click();
  await page.getByRole('menuitem', { name: 'Vai all’autore' }).click();
  await opened(page, id);
  await checkA11y(page);
});

test('each coauthor retains the corresponding id on the card, in the menu and on the book', async ({
  page
}) => {
  const book = await crossing(page);
  const shared = { ...book, authors: ['Ada North', 'Bea West'], author_ids: [1, 42] };
  await page.route('**/api/audiobooks?sort=added*', (route) =>
    route.fulfill({ json: { total: 1, items: [shared] } })
  );
  await page.route('**/api/audiobooks/' + book.id, async (route) => {
    const response = await route.fetch();
    await route.fulfill({ response, json: { ...(await response.json()), book: shared } });
  });
  await page.route('**/api/audiobooks/authors', (route) =>
    route.fulfill({
      json: {
        items: shared.authors.map((name, i) => ({ name, tag_name: name, id: shared.author_ids[i] }))
      }
    })
  );
  await page.route('**/api/audiobooks/authors/42', (route) =>
    route.fulfill({ json: { id: 42, name: 'Bea West', tag_name: 'Bea West' } })
  );
  await page.goto('/audiobooks');
  const card = page.getByRole('article');
  for (const name of shared.authors) {
    await expect(card.getByRole('link', { name })).toHaveAttribute(
      'href',
      '/authors/' + shared.author_ids[shared.authors.indexOf(name)]
    );
  }
  await card.getByRole('link', { name: 'Crossing' }).focus();
  await card.getByRole('button', { name: 'Altre azioni per Crossing' }).click();
  await page.getByRole('menuitem', { name: 'Vai a Bea West' }).click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Bea West');
  await page.goto('/audiobooks/' + book.id);
  const header = page.getByRole('region', { name: 'Audiolibro', exact: true });
  await expect(header.getByRole('link', { name: 'Bea West' })).toHaveAttribute(
    'href',
    '/authors/42'
  );
  await checkA11y(page);
});
