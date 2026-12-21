import AxeBuilder from '@axe-core/playwright';
import { openCard } from './users';
import { newUser } from './accounts';
import { checkA11y, expect, test } from './fixtures';

// The layout of the Users page: its headings, and the page on a phone.
test.use({ locale: 'it-IT' });

test('the headings go down one level at a time', async ({ page, browserName }) => {
  const name = await newUser(page, `titoli-${browserName}`);
  await openCard(page, name);
  await expect(
    page.getByRole('heading', { level: 2, name: 'Accesso con Authentik' })
  ).toBeVisible();
  await expect(page.getByRole('heading', { level: 3, name: 'Ruolo' })).toBeVisible();
  // checkA11y fails on serious violations only; heading-order is moderate.
  const { violations } = await new AxeBuilder({ page }).withRules(['heading-order']).analyze();
  expect(violations).toEqual([]);
});

test('the selected tab, selected card and the new password button in the header', async ({
  page,
  browserName
}) => {
  const name = await newUser(page, `layout-${browserName}`);
  await openCard(page, name);
  await expect(page.getByRole('tab', { name: /^Utenti/, selected: true })).toBeVisible();
  const row = page
    .getByRole('list', { name: 'Elenco utenti' })
    .getByRole('button', { name: new RegExp(name) });
  await expect(row).toHaveAttribute('aria-pressed', 'true');
  await expect(row).toHaveAccessibleName(new RegExp(name + '.*Utente.*Connesso ora'));
  const header = page
    .locator('header')
    .filter({ has: page.getByRole('heading', { level: 2, name }) });
  await expect(header.getByRole('button', { name: 'Link per una nuova password' })).toBeVisible();
  await checkA11y(page);
});

test.describe('on a phone', () => {
  test.use({ viewport: { width: 390, height: 844 } });

  test('no text of the list is cut, and the link button wraps', async ({ page, browserName }) => {
    const name = await newUser(page, `telefono-lungo-${browserName}`);
    await openCard(page, name);
    const list = page.getByRole('list', { name: 'Elenco utenti' });
    const boxes = await list
      .getByRole('button')
      .evaluateAll((nodes) => nodes.map((el) => el.getBoundingClientRect().top));
    expect(boxes).toHaveLength(2);
    expect(boxes[0]).toBe(boxes[1]);
    await page.getByRole('switch', { name: 'Radio', exact: true }).click();
    await expect(
      page.getByRole('status').filter({ hasText: 'Modifiche non salvate' })
    ).toBeVisible();
    const cut = await list.evaluate((ul) =>
      [...ul.querySelectorAll('span')]
        .filter((el) => el.scrollWidth > el.clientWidth + 1)
        .map((el) => el.textContent)
    );
    expect(cut).toEqual([]);
    const reset = page.getByRole('button', {
      name: 'Link per una nuova password'
    });
    const box = (await reset.boundingBox())!;
    expect(box.x + box.width).toBeLessThanOrEqual(390);
    await checkA11y(page);
  });
});
