import type { Page } from '@playwright/test';
import { newUser } from './accounts';
import { checkA11y, expect, serverInfo, test } from './fixtures';
import { openCard } from './users';

test.use({ locale: 'it-IT' });

async function authentik(page: Page) {
  const { admin } = await (await page.request.get('/api/server/info')).json();
  await serverInfo(page, {
    public_url: 'https://music.example.org/',
    admin: {
      ...admin,
      oidc: { issuer_url: 'https://auth.example.org/', client_id: 'music-client' }
    }
  });
  let checks = 0;
  await page.route('**/api/admin/connections', async (route) => {
    checks++;
    await route.fulfill({
      json: [
        {
          name: 'oidc',
          state: checks === 1 ? 'error' : 'ok',
          message: checks === 1 ? 'Provider offline' : null,
          variables: ['MELODICO_PUBLIC_URL', 'MELODICO_OIDC__CLIENT_ID'],
          optional_variables: []
        }
      ]
    });
  });
}

test('without OIDC, the tab points to services', async ({ page }) => {
  await newUser(page, 'admin-off', 'admin');
  await serverInfo(page, { public_url: null });
  await page.goto('/settings/users');
  await expect(page.getByText('Authentik non è configurato')).toBeVisible();
  await expect(page.getByText('nessun utente collegato')).toBeVisible();
  const card = page.getByRole('region', { name: 'Accesso con Authentik' });
  await expect(card.getByText('Serve l’indirizzo pubblico')).toBeVisible();
  await expect(card).not.toContainText('/api/auth/oidc/callback');
  await expect(
    page.getByRole('link', { name: 'Si configura nella scheda AI e servizi.' })
  ).toHaveAttribute('href', '/settings/services');
  await checkA11y(page);
});

test('missing email, connection error, retry and Authentik guide', async ({ page }) => {
  await newUser(page, 'admin-oidc', 'admin');
  await authentik(page);
  await page.goto('/settings/users');
  await expect(page.getByText('Non collegabile ad Authentik')).toBeVisible();
  const card = page.getByRole('region', { name: 'Accesso con Authentik' });
  await expect(card.getByRole('alert')).toHaveText('Provider offline');
  await expect(card).toContainText('https://auth.example.org/');
  await expect(card).toContainText('music-client');
  await expect(card).toContainText('https://music.example.org/api/auth/oidc/callback');
  await expect(card.locator('strong')).toHaveText('verificata');
  await expect(card).toContainText('crea prima l’utente con quella email');
  await checkA11y(page);
  await card.getByRole('button', { name: 'Verifica di nuovo' }).click();
  await expect(card.getByRole('alert')).toHaveCount(0);
  await expect(card.getByText('Connessione riuscita')).toBeVisible();
  const guide = card.getByRole('button', { name: 'Come configurare' });
  await guide.click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByRole('tab', { name: 'Authentik', selected: true })).toBeVisible();
  await expect(dialog.getByRole('textbox').first()).toHaveValue(
    'https://music.example.org/api/auth/oidc/callback'
  );
  await checkA11y(page);
  await page.keyboard.press('Escape');
  await expect(guide).toBeFocused();
});

for (const local of [true, false]) {
  test(
    'linked account ' + (local ? 'with password can unlink' : 'without password stays linked'),
    async ({ page }) => {
      const name = await newUser(page, 'linked');
      await newUser(page, 'oidc-viewer', 'admin');
      await authentik(page);
      let linked = true;
      let id: number;
      await page.route('**/api/admin/users', async (route) => {
        const response = await route.fetch();
        const body = await response.json();
        const user = body.users.find((u: { username: string }) => u.username === name);
        id = user.id;
        Object.assign(user, {
          email: 'anna@example.org',
          oidc: linked,
          local_password: local,
          oidc_linked_at: linked && local ? Date.UTC(2026, 11, 4, 12) / 1000 : null
        });
        await route.fulfill({ response, json: body });
      });
      await page.route('**/api/admin/users/*/oidc', async (route) => {
        expect(route.request().method()).toBe('DELETE');
        expect(new URL(route.request().url()).pathname).toBe('/api/admin/users/' + id + '/oidc');
        linked = false;
        await route.fulfill({ status: 204 });
      });
      await openCard(page, name);
      const detail = page.getByRole('region', { name, exact: true });
      await expect(detail.getByText('Collegato ad Authentik', { exact: true })).toBeVisible();
      await expect(detail.getByRole('button', { name: 'Modifica email' })).toHaveCount(0);
      await expect(page.getByText('1 utente collegato', { exact: true })).toBeVisible();
      const unlink = detail.getByRole('button', { name: 'Scollega' });
      const reset = detail.getByRole('button', { name: 'Link per una nuova password' });
      await checkA11y(page);
      if (!local) {
        await expect(detail).toContainText(
          'Tramite l’email verificata anna@example.org. Entra solo con Authentik.'
        );
        await expect(unlink).toHaveCount(0);
        await expect(reset).toHaveCount(0);
        return;
      }
      await expect(detail).toContainText('Password e Authentik');
      await expect(detail).toContainText('dal 4 dicembre 2026.');
      await expect(reset).toBeVisible();
      await unlink.click();
      await expect(
        page.getByText(name + ' scollegato da Authentik. Può ancora entrare con la password.')
      ).toBeVisible();
      await expect(detail.getByText('Non ancora collegato ad Authentik')).toBeVisible();
      await expect(detail).toContainText('se Authentik indica anna@example.org come verificata.');
      await expect(detail.getByRole('button', { name: 'Modifica email' })).toBeVisible();
      await expect(unlink).toHaveCount(0);
      await expect(page.getByText('nessun utente collegato')).toBeVisible();
      await checkA11y(page);
    }
  );
}
