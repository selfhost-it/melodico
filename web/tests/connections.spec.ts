import { checkA11y, expect, signIn, test } from './fixtures';

// Settings → Connections, in Italian. The server of the tests has no OIDC:
// the other two states come from answers made up here.
test.use({ locale: 'it-IT' });

const variables = [
  'MELODICO_PUBLIC_URL',
  'MELODICO_OIDC__ISSUER_URL',
  'MELODICO_OIDC__CLIENT_ID',
  'MELODICO_OIDC__CLIENT_SECRET'
];

test.beforeEach(async ({ page }) => {
  await signIn(page);
});

test('without OIDC the row is grey, with the variables to set and no field', async ({ page }) => {
  await page.goto('/settings');
  const section = page.getByRole('region', { name: 'Connessioni' });
  // The AI providers have their rows too, not configured on the server of the tests.
  const oidc = section.locator('li').filter({ hasText: 'Accesso con Authentik (OIDC)' }).first();
  await expect(oidc.getByText('Da configurare')).toBeVisible();
  for (const variable of variables) await expect(oidc.getByText(variable)).toBeVisible();
  // One item each, so the names never run together.
  await expect(oidc.locator('li:has(> code)')).toHaveCount(variables.length);
  await expect(section.locator('input, textarea')).toHaveCount(0);
  await checkA11y(page);
});

test('a check that works shows a green tick', async ({ page }) => {
  await page.route('**/api/admin/connections', (route) =>
    route.fulfill({ json: [{ name: 'oidc', variables, state: 'ok', message: null }] })
  );
  await page.goto('/settings');
  const section = page.getByRole('region', { name: 'Connessioni' });
  await expect(section.getByText('Connessione riuscita')).toBeVisible();
  await expect(section.getByText('MELODICO_OIDC__CLIENT_SECRET')).toHaveCount(0);
  await checkA11y(page);
});

test('a failed check shows a red cross with the message, and checks again on demand', async ({
  page
}) => {
  const message = 'cannot reach auth.example.org:443: connection refused';
  let asked = 0;
  await page.route('**/api/admin/connections', (route) => {
    asked += 1;
    return route.fulfill({ json: [{ name: 'oidc', variables, state: 'error', message }] });
  });
  await page.goto('/settings');
  const section = page.getByRole('region', { name: 'Connessioni' });
  await expect(section.getByText('Connessione non riuscita')).toBeVisible();
  await expect(section.getByText(message)).toBeVisible();
  await checkA11y(page);
  await expect.poll(() => asked).toBe(1);
  await section.getByRole('button', { name: 'Verifica di nuovo' }).click();
  await expect.poll(() => asked).toBe(2);
  await expect(section.getByText(message)).toBeVisible();
});

test('checking again keeps the list, the scroll and the focus in place', async ({ page }) => {
  let release = () => {};
  let asked = 0;
  await page.route('**/api/admin/connections', async (route) => {
    asked += 1;
    // The second check waits until the test has looked at the page.
    if (asked > 1) await new Promise<void>((done) => (release = done));
    await route.fulfill({ json: [{ name: 'oidc', variables, state: 'ok', message: null }] });
  });
  await page.goto('/settings');
  const section = page.getByRole('region', { name: 'Connessioni' });
  await expect(section.getByText('Connessione riuscita')).toBeVisible();
  const button = section.getByRole('button', { name: 'Verifica di nuovo' });
  await button.scrollIntoViewIfNeeded();
  const scrolled = await page.evaluate(() => scrollY);
  await button.focus();
  await page.keyboard.press('Enter');
  const busy = section.getByRole('button', { name: 'Verifica in corso…' });
  await expect(busy).toHaveAttribute('aria-disabled', 'true');
  await expect(section.getByText('Connessione riuscita')).toBeVisible();
  await expect(busy).toBeFocused();
  expect(await page.evaluate(() => scrollY)).toBe(scrolled);
  // A press while it checks asks nothing more.
  await page.keyboard.press('Enter');
  await expect.poll(() => asked).toBe(2);
  release();
  await expect(button).toBeFocused();
  expect(asked).toBe(2);
  expect(await page.evaluate(() => scrollY)).toBe(scrolled);
  await checkA11y(page);
});
