import type { Page } from '@playwright/test';
import { newUser } from './accounts';
import { expect } from './fixtures';

/**
 * Signs `page` in as an admin of its own and opens the card of `name`. Not the shared admin: its
 * hundreds of sessions over a run fill its own card, which /users opens first, and slow axe.
 */
export async function openCard(page: Page, name: string): Promise<void> {
  await newUser(page, `gestore-${Math.random().toString(36).slice(2, 8)}`, 'admin');
  await page.goto('/settings/users');
  await page.getByLabel('Cerca utente').fill(name);
  await page
    .getByRole('list', { name: 'Elenco utenti' })
    .getByRole('button', { name: new RegExp(name) })
    .click();
  await expect(page.getByRole('heading', { level: 2, name })).toBeVisible();
}
