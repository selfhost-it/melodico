import type { Page } from '@playwright/test';
import { checkA11y, expect, signIn, test } from './fixtures';

// Settings → AI and services, including Monitoring, in Italian. The test server has no AI key.
// Both successful and failed provider responses are simulated here.
// The failed models answer 502, and the browser reports it.
test.use({ locale: 'it-IT', expectedErrors: [/status of 502/] });

const key = 'MELODICO_AI__OPENAI__API_KEY';
const refused = 'the API key is not valid or may not use this model';
const names = ['track_match', 'smart_from_text', 'cover_prompt', 'cover_image'];

/** The AI settings with OpenAI configured, its costs accepted if `costs`, and `assigned` functions. */
function settings(costs: boolean, assigned: Record<string, string> = {}) {
  const providers = ['openai', 'google', 'anthropic', 'xai', 'moonshot', 'ollama'].map((name) => ({
    name,
    configured: name === 'openai',
    images: name === 'openai' || name === 'google',
    costs: name === 'openai' && costs ? { by: 'admin', at: 1_765_000_000 } : null
  }));
  const functions = names.map((name) => ({
    name,
    image: name === 'cover_image',
    provider: assigned[name] ? 'openai' : null,
    model: assigned[name] ?? null
  }));
  return { providers, functions };
}

/** OpenAI in Monitoring, in `state`. */
async function connection(page: Page, state: 'ok' | 'error') {
  await page.route('**/api/admin/connections', (route) =>
    route.fulfill({
      json: [
        { name: 'openai', variables: [key], state, message: state === 'error' ? refused : null }
      ]
    })
  );
}

test.beforeEach(async ({ page }) => {
  await signIn(page);
});

test('without a key the provider is grey in Monitoring and the section asks for no key', async ({
  page
}) => {
  await page.goto('/settings/services');
  const connections = page.getByRole('region', { name: 'Monitoraggio' });
  const openai = connections.getByRole('article', { name: 'OpenAI' });
  await expect(openai.getByText('Non configurato')).toBeVisible();
  await expect(openai.getByText('1 variabile')).toBeVisible();
  await expect(
    page.getByRole('note', { name: 'Le funzioni AI possono avere un costo' })
  ).toBeVisible();
  const ai = page.getByRole('region', { name: 'Provider AI' });
  await expect(ai.getByText(/Nessun provider configurato/)).toBeVisible();
  await expect(
    ai.getByText(/^Inviamo ai provider solo quanto serve a una copertina generata/)
  ).toBeVisible();
  await expect(ai.locator('input:not([type="number"]), textarea')).toHaveCount(0);
  await checkA11y(page);
});

test('a provider that works: the costs ticked, then a model for a function', async ({ page }) => {
  await connection(page, 'ok');
  let accepted = false;
  let assigned: unknown = null;
  await page.route('**/api/admin/ai', (route) => route.fulfill({ json: settings(accepted) }));
  await page.route('**/api/admin/ai/costs/openai', (route) => {
    accepted = (route.request().postDataJSON() as { accepted: boolean }).accepted;
    return route.fulfill({ json: settings(accepted, assigned ? { cover_prompt: 'gpt-a' } : {}) });
  });
  await page.route('**/api/admin/ai/models/openai*', (route) =>
    route.fulfill({ json: ['gpt-a', 'gpt-b'] })
  );
  await page.route('**/api/admin/ai/functions/cover_prompt', (route) => {
    assigned = route.request().postDataJSON();
    return route.fulfill({ json: settings(true, { cover_prompt: 'gpt-a' }) });
  });
  await page.goto('/settings/services');
  await expect(
    page.getByRole('region', { name: 'Monitoraggio' }).getByText(/Tutto a posto/)
  ).toBeVisible();
  const ai = page.getByRole('region', { name: 'Funzioni AI' });
  const providers = page.getByRole('region', { name: 'Provider AI' });
  const toggle = providers.getByRole('switch', { name: /OpenAI/ });
  const costs = providers.getByRole('checkbox', {
    name: /Confermo che i costi delle chiamate a OpenAI/
  });
  const confirm = providers.getByRole('button', { name: 'Attiva', exact: true });
  await expect(ai.getByText(/Attiva almeno un provider/)).toBeVisible();
  await toggle.click();
  await expect(costs).toBeFocused();
  await expect(confirm).toBeDisabled();
  await checkA11y(page);
  await costs.check();
  await page.keyboard.press('Escape');
  await expect(toggle).toBeFocused();
  await toggle.click();
  await expect(costs).not.toBeChecked();
  await providers.getByRole('button', { name: 'Annulla' }).click();
  await expect(toggle).toBeFocused();
  expect(accepted).toBe(false);
  await toggle.click();
  await costs.check();
  await confirm.click();
  await expect(providers.getByText(/Accettato da admin/)).toBeVisible();
  await expect(toggle).toBeChecked();
  // The functions deferred to v2 have no row; the covers keep theirs.
  await expect(ai.getByRole('group')).toHaveCount(2);
  await expect(ai.getByRole('group', { name: 'Abbinamento dei brani con Deezer' })).toHaveCount(0);
  await expect(ai.getByRole('group', { name: 'Playlist smart da una descrizione' })).toHaveCount(0);
  const row = ai.getByRole('group', { name: 'Descrizione delle copertine' });
  await row.getByRole('combobox', { name: /^Provider/ }).click();
  await page.getByRole('option', { name: 'OpenAI' }).click();
  await row.getByRole('combobox', { name: /^Modello/ }).click();
  await page.getByRole('option', { name: 'gpt-a' }).click();
  await expect.poll(() => assigned).toEqual({ provider: 'openai', model: 'gpt-a' });
  await expect(row.getByRole('combobox', { name: 'Modello gpt-a' })).toBeVisible();
  await checkA11y(page);
  await toggle.click();
  await expect(toggle).not.toBeChecked();
  expect(accepted).toBe(false);
  await expect(row.getByRole('combobox', { name: 'Provider Spenta' })).toBeVisible();
  await expect(row.getByRole('combobox', { name: /Modello/ })).toHaveCount(0);
  await toggle.click();
  await costs.check();
  await confirm.click();
  await expect(row.getByRole('combobox', { name: 'Modello gpt-a' })).toBeVisible();
});

test('a provider that fails: the error and the reason of the models', async ({ page }) => {
  await connection(page, 'error');
  await page.route('**/api/admin/ai', (route) => route.fulfill({ json: settings(true) }));
  await page.route('**/api/admin/ai/models/openai*', (route) =>
    route.fulfill({
      status: 502,
      json: { error: { code: 'provider_error', message: refused } }
    })
  );
  await page.goto('/settings/services');
  const connections = page.getByRole('region', { name: 'Monitoraggio' });
  await expect(connections.getByText('Errore')).toBeVisible();
  await expect(connections.getByText(refused)).toBeVisible();
  const ai = page.getByRole('region', { name: 'Funzioni AI' });
  const row = ai.getByRole('group', { name: 'Immagine delle copertine' });
  await row.getByRole('combobox', { name: /^Provider/ }).click();
  await page.getByRole('option', { name: 'OpenAI' }).click();
  await expect(row.getByText(/I modelli del provider non si possono leggere/)).toBeVisible();
  await expect(row.getByText(refused)).toBeVisible();
  await checkA11y(page);
});

test('the daily limits are saved and stay after a reload', async ({ page }) => {
  await page.goto('/settings/services');
  const ai = page.getByRole('region', { name: 'Funzioni AI' });
  await ai.getByLabel('Testo, per utente e funzione').fill('40');
  await ai.getByLabel('Immagini, per tutto il server').fill('80');
  await ai.getByRole('button', { name: 'Salva' }).click();
  await expect(page.getByText('Impostazioni salvate.')).toBeVisible();
  await page.reload();
  const again = page.getByRole('region', { name: 'Funzioni AI' });
  await expect(again.getByLabel('Testo, per utente e funzione')).toHaveValue('40');
  await expect(again.getByLabel('Immagini, per tutto il server')).toHaveValue('80');
});

test('the subheadings of the section are larger than its text and labels', async ({ page }) => {
  await page.goto('/settings/services');
  const heading = page.getByRole('heading', { level: 3, name: 'Limiti al giorno' });
  const size = (locator: ReturnType<Page['locator']>) =>
    locator.evaluate((el) => parseFloat(getComputedStyle(el).fontSize));
  const form = page.locator('form').filter({ has: heading });
  const own = await size(heading);
  expect(own).toBeGreaterThan(await size(form.locator('p').first()));
  expect(own).toBeGreaterThan(await size(form.locator('label').first()));
});
