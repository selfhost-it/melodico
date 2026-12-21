import { newUser, password, signInAs } from './accounts';
import { checkA11y, expect, madeUsers, test } from './fixtures';
import { user } from './user';

// "Aggiungi utente" on the Users page, in Italian.
test.use({ locale: 'it-IT' });
// Each test signs in as an admin of its own: the shared admin collects hundreds of sessions over a run,
// and its own card, which /users opens first, then makes each axe scan take 9 to 13 s.

test('the admin creates a user from the keyboard alone, who then signs in', async ({
  page,
  playwright,
  baseURL,
  browserName
}) => {
  const name = `nuovo-${browserName}-${Date.now()}`;
  await newUser(page, `crea-${browserName}`, 'admin');
  await page.goto('/settings/users');
  await page.getByRole('button', { name: 'Aggiungi utente' }).focus();
  await page.keyboard.press('Enter');
  const dialog = page.getByRole('dialog', { name: 'Nuovo utente' });
  await expect(dialog.getByLabel('Nome utente')).toBeFocused();
  await expect(dialog.getByRole('radio')).toHaveCount(0);
  await expect(dialog.locator('input')).toHaveCount(3);
  await checkA11y(page);

  await page.keyboard.type(name);
  await page.keyboard.press('Tab');
  await page.keyboard.type(`${name}@casa.lan`);
  await page.keyboard.press('Tab');
  await page.keyboard.type(password);
  await page.keyboard.press('Enter');
  madeUsers.push(name);
  await expect(page.getByText('Utente creato.')).toBeVisible();
  await expect(dialog).toBeHidden();
  const list = page.getByRole('list', { name: 'Elenco utenti' });
  await expect(list.getByRole('button', { name: new RegExp(name), pressed: true })).toBeVisible();
  await expect(page.getByRole('heading', { level: 2, name })).toBeVisible();

  const client = { request: await playwright.request.newContext({ baseURL }) };
  await signInAs(client, name);
  await client.request.dispose();
});

test.describe('errors', () => {
  // The browser logs the 409 of the username already used.
  test.use({ expectedErrors: [/409/] });

  test('a username already used and a weak password show on their field', async ({
    page,
    browserName
  }) => {
    await newUser(page, `errori-${browserName}`, 'admin');
    await page.goto('/settings/users');
    await page.getByRole('button', { name: 'Aggiungi utente' }).click();
    const dialog = page.getByRole('dialog', { name: 'Nuovo utente' });
    const username = dialog.getByLabel('Nome utente');
    const first = dialog.getByLabel('Password', { exact: true });
    const email = dialog.getByLabel('Indirizzo email (facoltativo)');
    const create = dialog.getByRole('button', { name: 'Crea', exact: true });

    await username.fill(user.username);
    await first.fill('corta');
    await email.fill('incorrect');
    await create.click();
    await expect(first).toHaveAccessibleDescription(
      'Almeno 10 caratteri, diversa dal nome utente.'
    );
    await expect(first).toHaveAttribute('aria-invalid', 'true');

    await first.fill(password);
    await expect(email).toHaveAttribute('aria-invalid', 'true');
    await email.fill('');
    await create.click();
    await expect(username).toHaveAccessibleDescription('Questo nome utente è già in uso.');
    await expect(dialog).toBeVisible();
    await checkA11y(page);
  });
});
