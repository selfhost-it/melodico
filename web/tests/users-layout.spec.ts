import AxeBuilder from '@axe-core/playwright';
import type { Page } from '@playwright/test';
import { newUser } from './accounts';
import { checkA11y, expect, test } from './fixtures';

// The layout of the Users page: its headings, and the page on a phone.
test.use({ locale: 'it-IT' });

/** Signs `page` in as an admin of its own (users.spec.ts) and opens the card of `name`. */
async function openCard(page: Page, name: string): Promise<void> {
  await newUser(page, `layout-${Math.random().toString(36).slice(2, 8)}`, 'admin');
  await page.goto('/users');
  await page.getByLabel('Cerca utente').fill(name);
  await page
    .getByRole('list', { name: 'Elenco utenti' })
    .getByRole('button', { name: new RegExp(name) })
    .click();
  await expect(page.getByRole('heading', { level: 2, name })).toBeVisible();
}

test('the headings go down one level at a time', async ({ page, browserName }) => {
  const name = await newUser(page, `titoli-${browserName}`);
  await openCard(page, name);
  await expect(page.getByRole('heading', { level: 2, name: 'Connessi ora' })).toBeVisible();
  await expect(page.getByRole('heading', { level: 3, name: 'Ruolo' })).toBeVisible();
  // checkA11y fails on serious violations only; heading-order is moderate.
  const { violations } = await new AxeBuilder({ page }).withRules(['heading-order']).analyze();
  expect(violations).toEqual([]);
});

test('a path, roles as pills and the new password button in the header', async ({
  page,
  browserName
}) => {
  const name = await newUser(page, `layout-${browserName}`);
  await openCard(page, name);
  const crumbs = page.getByRole('navigation', { name: 'Percorso' });
  await expect(crumbs.getByRole('link', { name: 'Amministrazione' })).toHaveAttribute(
    'href',
    '/settings'
  );
  await expect(crumbs.getByText('Utenti')).toHaveAttribute('aria-current', 'page');
  const row = page
    .getByRole('list', { name: 'Elenco utenti' })
    .getByRole('button', { name: new RegExp(name) });
  const pill = row.getByText('Utente', { exact: true });
  expect(await pill.evaluate((el) => getComputedStyle(el).borderTopLeftRadius)).not.toBe('0px');
  const header = page
    .locator('header')
    .filter({ has: page.getByRole('heading', { level: 2, name }) });
  await expect(
    header.getByRole('button', { name: 'Crea un link per scegliere una nuova password' })
  ).toBeVisible();
  await checkA11y(page);
});

test.describe('on a phone', () => {
  test.use({ viewport: { width: 390, height: 844 } });

  test('no text of the list is cut, and the link button wraps', async ({ page, browserName }) => {
    const name = await newUser(page, `telefono-lungo-${browserName}`);
    await openCard(page, name);
    const list = page.getByRole('list', { name: 'Elenco utenti' });
    await expect(list.getByText(/^Dal /).first()).toBeVisible();
    const cut = await list.evaluate((ul) =>
      [...ul.querySelectorAll('span')]
        .filter((el) => el.scrollWidth > el.clientWidth + 1)
        .map((el) => el.textContent)
    );
    expect(cut).toEqual([]);
    const reset = page.getByRole('button', {
      name: 'Crea un link per scegliere una nuova password'
    });
    const box = (await reset.boundingBox())!;
    expect(box.x + box.width).toBeLessThanOrEqual(390);
    await checkA11y(page);
  });
});
