import { newUser } from './accounts';
import { checkA11y, expect, test } from './fixtures';

test.use({ locale: 'it-IT' });

test('the collapsed menu identifies the admin and marks server settings', async ({ page }) => {
  const name = await newUser(page, 'admin-menu', 'admin');
  await page.goto('/settings/library');
  const nav = page.getByRole('navigation', { name: 'Navigazione principale' });
  await nav.getByRole('button', { name: 'Riduci il menu' }).click();
  await expect(nav).toHaveCSS('width', '76px');
  const button = nav.getByRole('button', { name: /Amministratore/ });
  await expect(button).toHaveAttribute('title', name);
  await expect(nav.getByText(/Server online/)).toHaveCount(0);
  await button.click();
  const menu = page.getByRole('menu', { name });
  await expect(menu.getByText(name)).toBeVisible();
  await expect(menu.getByText(/^Server online · /)).toBeVisible();
  await expect(menu.getByRole('menuitem', { name: 'Impostazioni del server' })).toHaveAttribute(
    'aria-current',
    'page'
  );
  await checkA11y(page);
  await page.mouse.click(600, 80);
  await expect(menu).toBeHidden();
  await button.click();
  await menu.getByRole('menuitem', { name: 'Preferenze' }).click();
  await expect(page).toHaveURL(/\/settings\/preferences$/);
  await expect(menu).toBeHidden();
});
