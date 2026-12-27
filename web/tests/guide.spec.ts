import { checkA11y, expect, serverInfo, signIn, test } from './fixtures';

test.use({ locale: 'it-IT' });

test.beforeEach(async ({ page }) => {
  await signIn(page);
});

test('open a guide, change service and installation, copy and return focus', async ({ page }) => {
  await serverInfo(page, { public_url: 'https://music.example.org/' });
  await page.addInitScript(() => {
    Object.defineProperty(navigator, 'clipboard', {
      value: {
        writeText: async (text: string) => {
          document.documentElement.dataset.copied = text;
        }
      }
    });
  });
  await page.goto('/settings/services');
  const opener = page
    .getByRole('article', { name: 'Authentik (OIDC)' })
    .getByRole('button', { name: 'Come configurare' });
  await opener.click();
  const dialog = page.getByRole('dialog');
  await expect(dialog).toHaveAccessibleName('Accesso con Authentik (OIDC)');
  await expect(dialog.getByText('Da configurare')).toBeVisible();
  await expect(dialog.locator('ol').getByRole('listitem')).toHaveCount(4);
  await expect(dialog.locator('ol')).toHaveAttribute('role', 'list');
  await expect(dialog.getByRole('button', { name: 'Chiudi' })).toBeFocused();
  await page.keyboard.press('Shift+Tab');
  await expect(dialog.getByRole('button', { name: 'Verifica di nuovo' })).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(dialog.getByRole('button', { name: 'Chiudi' })).toBeFocused();
  const variables = dialog.getByRole('textbox', { name: 'Variabili' });
  await expect(variables).toHaveValue(/MELODICO_PUBLIC_URL=https:\/\/music.example.org/);
  await expect(dialog.getByRole('textbox').first()).toHaveValue(
    'https://music.example.org/api/auth/oidc/callback'
  );
  await expect(dialog.getByText('deploy/melodico.env')).toBeVisible();
  await expect(dialog.getByRole('textbox').last()).toHaveValue('docker compose up -d');
  await expect(dialog.getByText(/nixos-rebuild/)).toHaveCount(0);
  await checkA11y(page);
  await dialog.getByRole('tab', { name: 'Authentik' }).focus();
  await page.keyboard.press('ArrowRight');
  await expect(dialog).toHaveAccessibleName('OpenAI');
  await expect(variables).toHaveValue('# OpenAI\nMELODICO_AI__OPENAI__API_KEY=<la tua chiave API>');
  await dialog.getByRole('tab', { name: 'Ollama' }).click();
  await dialog.getByRole('tab', { name: 'NixOS' }).click();
  await expect(dialog.getByText(/services.melodico.environmentFile/)).toBeVisible();
  await expect(dialog.getByText(/Solo se .*sudo nixos-rebuild switch/)).toBeVisible();
  await expect(dialog.getByRole('textbox').last()).toHaveValue('sudo systemctl restart melodico');
  await expect(variables).toHaveValue(/# MELODICO_AI__OLLAMA__PASSWORD=<password del proxy>/);
  const status = dialog.getByRole('tabpanel', { name: 'NixOS' }).getByRole('status').first();
  await expect(status).toHaveText('');
  await dialog.getByRole('button', { name: 'Copia Variabili' }).click();
  await expect(status).toHaveText('Copiato.');
  await expect(page.locator('html')).toHaveAttribute('data-copied', await variables.inputValue());
  await checkA11y(page);
  await page.keyboard.press('Escape');
  await expect(opener).toBeFocused();
  await opener.click();
  await expect(dialog).toHaveAccessibleName('Accesso con Authentik (OIDC)');
});

test('shows a failed check and refreshes the same connection in the drawer and card', async ({
  page
}) => {
  let checks = 0;
  await page.route('**/api/admin/connections', (route) => {
    checks++;
    return route.fulfill({
      json: [
        {
          name: 'openai',
          variables: ['EXAMPLE_KEY'],
          optional_variables: [],
          state: checks === 1 ? 'error' : 'ok',
          message: checks === 1 ? 'Invalid credential' : null
        }
      ]
    });
  });
  await page.goto('/settings/services');
  const card = page.getByRole('article', { name: 'OpenAI' });
  const opener = card.getByRole('button', { name: 'Guida' });
  await opener.click();
  const dialog = page.getByRole('dialog', { name: 'OpenAI' });
  await expect(dialog.getByRole('alert')).toHaveText('Invalid credential');
  const report = dialog.getByRole('region', { name: 'Cosa vede ora il server' });
  await expect(report.getByText('impostata (nascosta)')).toBeVisible();
  await expect(report.getByText('non riuscita')).toBeVisible();
  await expect(report).not.toContainText('=');
  await checkA11y(page);
  await report.getByRole('button', { name: 'Verifica di nuovo' }).click();
  await expect(report.getByText('riuscita', { exact: true })).toBeVisible();
  await expect(dialog.getByRole('alert')).toHaveCount(0);
  await dialog.getByRole('button', { name: 'Chiudi' }).click();
  await expect(opener).toBeFocused();
  await expect(card.getByText('Attivo')).toBeVisible();
  expect(checks).toBe(2);
});

test('on a phone the guide fills the screen and selects the example without clipboard access', async ({
  page
}) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.addInitScript(() =>
    Object.defineProperty(navigator, 'clipboard', { value: undefined })
  );
  await page.goto('/settings/services');
  await page
    .getByRole('article', { name: 'Anthropic' })
    .getByRole('button', { name: 'Come configurare' })
    .click();
  const dialog = page.getByRole('dialog');
  await expect(dialog).toHaveAccessibleName('Anthropic');
  expect((await dialog.boundingBox())!.width).toBe(390);
  await dialog.getByRole('tab', { name: 'Authentik' }).click();
  await expect(dialog).toHaveAccessibleName('Accesso con Authentik (OIDC)');
  expect(await dialog.evaluate((el) => el.scrollWidth - el.clientWidth)).toBe(0);
  const status = dialog
    .getByRole('tabpanel', { name: 'Docker Compose' })
    .getByRole('status')
    .first();
  await expect(status).toHaveText('');
  await dialog.getByRole('button', { name: 'Copia Variabili' }).click();
  await expect(status).toHaveText(/Copia non riuscita/);
  const field = dialog.getByRole('textbox', { name: 'Variabili' });
  await expect(field).toBeFocused();
  expect(
    await field.evaluate((el: HTMLTextAreaElement) => el.selectionEnd - el.selectionStart)
  ).toBe((await field.inputValue()).length);
  await checkA11y(page);
});

for (const locale of ['it-IT', 'en-US']) {
  test.describe(`Linux installation in ${locale}`, () => {
    test.use({ locale });

    test('shows the systemd environment file and restart command', async ({ page }) => {
      await page.goto('/settings/services');
      await page
        .getByRole('article', { name: 'Authentik (OIDC)' })
        .getByRole('button', { name: locale === 'it-IT' ? 'Come configurare' : 'How to configure' })
        .click();
      const dialog = page.getByRole('dialog');
      const linux = 'Linux (systemd)';
      await dialog.getByRole('tab', { name: linux }).click();
      const panel = dialog.getByRole('tabpanel', { name: linux });
      await expect(panel.getByText('/etc/melodico/melodico.env')).toBeVisible();
      await expect(panel.getByRole('textbox').last()).toHaveValue(
        'sudo systemctl restart melodico'
      );
      await expect(dialog.getByText(/nixos-rebuild/)).toHaveCount(0);
      await checkA11y(page);
      await page.setViewportSize({ width: 360, height: 800 });
      expect(await dialog.evaluate((el) => el.scrollWidth - el.clientWidth)).toBe(0);
      await checkA11y(page);
    });
  });
}
