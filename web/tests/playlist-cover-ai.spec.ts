import type { Page } from '@playwright/test';
import type { Panel, CoverImage } from '../src/lib/playlists/cover';
import { newUser } from './accounts';
import { checkA11y, expect, serverInfo, test } from './fixtures';
import { makePlaylist, headers, covers, mosaic, openPanel, png } from './cover-helpers';

test.use({ locale: 'it-IT' });

const draft = 'Una strada nella notte, luci sfocate, toni blu.';
function gate() {
  let release!: () => void;
  const wait = new Promise<void>((resolve) => {
    release = resolve;
  });
  return { release, wait };
}

// Only suggestions, image generation and their metadata are simulated.
// Saving, reading, choosing and deleting the images go through the real server.
async function setup(
  page: Page,
  { used = 3, limit = 10, withAlbums = false, activeAi = false } = {}
) {
  await serverInfo(page, { features: { ai: true, ai_cover: true, radio: false, deezer: false } });
  await newUser(page, 'cover-ai', 'admin');
  const id = await makePlaylist(page);
  if (withAlbums) await mosaic(page, id);
  const path = `/api/playlists/${id}/covers`;
  const images = new Map<number, CoverImage>();
  if (activeAi) {
    const data = await png(page, 640, '#933842');
    const saved = await page.request.post(path + '/upload', { headers, data });
    expect(saved.status()).toBe(201);
    const image = (await saved.json()) as CoverImage;
    images.set(image.id, { ...image, source: 'ai', description: draft });
    const applied = await page.request.put(`/api/playlists/${id}/cover`, {
      headers,
      data: { mode: 'image', image_id: image.id }
    });
    expect(applied.status()).toBe(204);
  }
  const prompt = gate(),
    generation = gate();
  const sent: unknown[] = [];
  const failures: string[] = [];
  await page.route(`**/api/playlists/${id}/cover/prompt?lang=it`, async (route) => {
    await prompt.wait;
    await route.fulfill({ json: { prompt: draft, refined: false } });
  });
  await page.route(`**${path}`, async (route) => {
    const response = await route.fetch();
    const data = (await response.json()) as Panel;
    data.images = data.images.map((row) => images.get(row.id) ?? row);
    if (data.cover_id && images.has(data.cover_id)) data.cover_kind = 'ai';
    data.usage = { used: used + images.size, limit };
    await route.fulfill({ response, json: data });
  });
  const data = await png(page);
  await page.route(`**${path}/generate`, async (route) => {
    const body = route.request().postDataJSON() as { description: string };
    sent.push(body);
    await generation.wait;
    const reason = failures.shift();
    if (reason) {
      const limited = reason === 'ai_user_limit';
      await route.fulfill({
        status: limited ? 429 : 502,
        json: {
          error: {
            code: limited ? reason : 'provider_error',
            message: 'failed',
            details: { reason }
          }
        }
      });
      return;
    }
    const result = await page.request.post(path + '/upload', { headers, data });
    expect(result.status()).toBe(201);
    const saved = (await result.json()) as CoverImage;
    const image = { ...saved, source: 'ai', description: body.description };
    images.set(saved.id, image);
    await route.fulfill({ status: 201, json: image });
  });
  const dialog = await openPanel(page, id);
  if (!activeAi) {
    await expect(dialog.getByRole('note')).toHaveCount(0);
    await dialog.getByRole('radio', { name: /Generata con l’AI/ }).click();
  }
  const input = dialog.getByRole('textbox', { name: 'Descrizione dell’immagine' });
  const generate = dialog.getByRole('button', { name: 'Genera', exact: true });
  const apply = dialog.getByRole('button', { name: 'Usa questa copertina' });
  return { id, dialog, input, generate, apply, prompt, generation, sent, failures };
}

test('suggests, generates, reuses a description and waits for confirmation', async ({ page }) => {
  test.setTimeout(90000);
  await page.emulateMedia({ reducedMotion: 'reduce' });
  const { id, dialog, input, generate, apply, prompt, generation, sent } = await setup(page);
  const note = dialog.getByRole('note');
  await expect(note).toContainText('Ogni «Genera» costa.');
  await expect(note).toContainText('Oggi: 3 di 10 immagini');
  await expect(note.getByRole('progressbar', { name: 'Immagini usate oggi' })).toHaveAttribute(
    'aria-valuenow',
    '3'
  );
  await expect(generate).toBeDisabled();
  await expect(input).toHaveAccessibleDescription(
    'Aggiunto sempre: immagine quadrata 1024 × 1024, senza testo né loghi, senza persone reali.'
  );
  await checkA11y(page);
  await dialog.getByRole('button', { name: 'Suggerisci' }).click();
  await expect(dialog.getByRole('button', { name: 'Leggo la playlist…' })).toBeDisabled();
  await checkA11y(page);
  prompt.release();
  await expect(input).toHaveValue(draft);
  const another = dialog.getByRole('button', { name: 'Un’altra proposta' });
  await expect(another).toBeEnabled();
  const description = draft + ' Una luna.';
  await input.fill(description);
  await generate.click();
  const spinning = dialog.getByRole('button', { name: 'Creo la copertina…' });
  await expect(spinning).toBeDisabled();
  await expect(spinning.locator('span').first()).toHaveCSS('animation-name', 'none');
  await expect(dialog.locator('[aria-busy=true]')).toHaveText('Creo la copertina…');
  await expect(dialog.getByText('Anteprima · in creazione')).toBeVisible();
  await expect(dialog.getByRole('listitem', { name: 'Copertina in creazione' })).toBeVisible();
  await expect(another).toBeDisabled();
  await expect(apply).toBeDisabled();
  await checkA11y(page);
  generation.release();
  await expect(dialog.getByText('Anteprima · creata adesso')).toBeVisible();
  expect(sent).toEqual([{ description }]);
  await expect(note).toContainText('Oggi: 4 di 10 immagini');
  await expect(
    dialog.getByRole('button', { name: 'Copertina creata con l’AI adesso' })
  ).toHaveAttribute('aria-pressed', 'true');
  expect((await covers(page, id)).cover_kind).toBe('collage');
  await input.fill('');
  await dialog.getByRole('button', { name: 'Riusa la descrizione' }).click();
  await expect(input).toHaveValue(description);
  await checkA11y(page);
  await apply.click();
  await expect(dialog).toBeHidden();
  const panel = await covers(page, id);
  expect(panel.cover_id).toBe(panel.images[0].id);
});

test('switching to automatic during generation restores the active mosaic', async ({ page }) => {
  test.setTimeout(90000);
  const { dialog, input, generate, generation, apply } = await setup(page, { withAlbums: true });
  await input.fill(draft);
  await generate.click();
  await expect(dialog.getByText('Anteprima · in creazione')).toBeVisible();
  await dialog.getByRole('radio', { name: 'Automatica' }).click();
  const preview = dialog.getByRole('img', { name: /Copertina automatica/ });
  await expect(preview.locator('img')).toHaveCount(4);
  await expect(dialog.getByText('In uso adesso')).toBeVisible();
  await expect(dialog.getByText('Anteprima · copertina automatica')).toBeVisible();
  await expect(dialog.locator('[aria-busy=true]')).toHaveCount(0);
  await expect(dialog.getByRole('listitem', { name: 'Copertina in creazione' })).toBeVisible();
  await expect(apply).toBeDisabled();
  await checkA11y(page);
  generation.release();
  await expect(dialog.getByRole('button', { name: /Copertina creata con l’AI/ })).toBeVisible();
  await expect(dialog.getByRole('radio', { name: 'Automatica' })).toBeChecked();
  await expect(preview.locator('img')).toHaveCount(4);
});

test('returning to AI restores progress and then previews the new cover', async ({ page }) => {
  test.setTimeout(90000);
  const { dialog, input, generate, generation } = await setup(page);
  await input.fill(draft);
  await generate.click();
  const caption = dialog.getByText('Anteprima · in creazione');
  await expect(caption).toBeVisible();
  await dialog.getByRole('radio', { name: 'Automatica' }).click();
  await expect(caption).toBeHidden();
  await dialog.getByRole('radio', { name: /Generata con l’AI/ }).click();
  await expect(dialog.locator('[aria-busy=true]')).toHaveText('Creo la copertina…');
  await expect(caption).toBeVisible();
  await checkA11y(page);
  generation.release();
  await expect(dialog.getByRole('img', { name: 'Copertina generata' })).toBeVisible();
  await expect(dialog.getByText('Anteprima · creata adesso')).toBeVisible();
  await expect(dialog.getByRole('button', { name: /Copertina creata con l’AI/ })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
});

test('an upload finishing after a switch to AI preserves the new selection and draft', async ({
  page
}) => {
  test.setTimeout(90000);
  const { id, dialog, input, generate } = await setup(page);
  await input.fill(draft);
  const upload = gate();
  const path = `**/api/playlists/${id}/covers/upload?name=luna.png`;
  await page.route(path, async (route) => {
    await upload.wait;
    await route.continue();
  });
  await dialog.getByRole('radio', { name: 'Carica un’immagine' }).click();
  const started = page.waitForRequest(path);
  await dialog
    .locator('input[type=file]')
    .setInputFiles({ name: 'luna.png', mimeType: 'image/png', buffer: await png(page) });
  await started;
  const ai = dialog.getByRole('radio', { name: /Generata con l’AI/ });
  await ai.click();
  await expect(ai).toBeChecked();
  await expect(generate).toBeDisabled();
  upload.release();
  const saved = dialog.getByRole('button', { name: /Immagine caricata adesso/ });
  await expect(saved).toHaveAttribute('aria-pressed', 'false');
  await expect(generate).toBeEnabled();
  await expect(ai).toBeChecked();
  await expect(input).toHaveValue(draft);
  await expect(dialog.getByText('Nessuna copertina creata.')).toBeVisible();
  await checkA11y(page);
});

test('a completed generation preserves the upload selected while waiting', async ({ page }) => {
  test.setTimeout(90000);
  const { dialog, input, generate, generation, apply } = await setup(page);
  await input.fill(draft);
  await generate.click();
  const pending = dialog.getByRole('listitem', { name: 'Copertina in creazione' });
  await expect(pending).toBeVisible();
  const upload = dialog.getByRole('radio', { name: 'Carica un’immagine' });
  await upload.click();
  const chooser = page.waitForEvent('filechooser');
  await dialog.getByRole('button', { name: 'Scegli un file' }).click();
  const picker = await chooser;
  await picker.setFiles({
    name: 'luna.png',
    mimeType: 'image/png',
    buffer: await png(page, 640, '#923b66')
  });
  const preview = dialog.getByRole('img', { name: 'Immagine caricata' });
  await expect(preview).toBeVisible();
  const src = await preview.getAttribute('src');
  await expect(pending).toBeVisible();
  await expect(apply).toBeDisabled();
  generation.release();
  await expect(dialog.getByRole('button', { name: /Copertina creata con l’AI/ })).toBeVisible();
  await expect(pending).toBeHidden();
  await expect(upload).toBeChecked();
  await expect(preview).toHaveAttribute('src', src!);
  await expect(dialog.getByText(/luna.png/)).toBeVisible();
  await expect(apply).toBeEnabled();
  await checkA11y(page);
});

test('the active AI cover keeps its badge over the generation shimmer', async ({ page }) => {
  test.setTimeout(90000);
  const { dialog, input, generate, generation } = await setup(page, { activeAi: true });
  const badge = dialog.locator('.preview').getByText('In uso adesso');
  await expect(badge).toBeVisible();
  await input.fill('Una montagna al tramonto.');
  await generate.click();
  const preview = dialog.locator('[aria-busy=true]');
  await expect(preview).toContainText('Creo la copertina…');
  await expect(preview.getByText('In uso adesso')).toBeVisible();
  await checkA11y(page);
  generation.release();
  await expect(dialog.getByText('Anteprima · creata adesso')).toBeVisible();
  await expect(badge).toBeHidden();
  await expect(dialog.getByText('In uso', { exact: true })).toBeVisible();
});

test('the daily limit disables only generation', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  const { dialog, input, generate } = await setup(page, { used: 10 });
  const body = dialog.locator('.dialog-body');
  await expect(body).toBeVisible();
  expect(await body.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
  await input.fill('Sera');
  await expect(generate).toBeDisabled();
  await expect(dialog.getByText('Limite di oggi raggiunto.')).toBeVisible();
  await expect(dialog.getByText('Oggi hai usato tutte le 10 immagini')).toBeVisible();
  await expect(dialog.getByRole('button', { name: 'Suggerisci' })).toBeEnabled();
  await checkA11y(page);
});

test('a zero image limit means generation is off for the user', async ({ page }) => {
  const { dialog, input, generate } = await setup(page, { used: 0, limit: 0 });
  await input.fill(draft);
  await expect(generate).toBeDisabled();
  await expect(dialog.getByText('La generazione di immagini è disattivata.')).toBeVisible();
  await expect(dialog.getByText('Limite di oggi raggiunto.')).toHaveCount(0);
  await checkA11y(page);
});

test('closing does not discard an image in progress', async ({ page }) => {
  const { id, dialog, input, generate, generation } = await setup(page);
  await input.fill(draft);
  const started = page.waitForRequest(`**/api/playlists/${id}/covers/generate`);
  await generate.click();
  await started;
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
  const done = page.waitForResponse(`**/api/playlists/${id}/covers/generate`);
  generation.release();
  await done;
  await page.getByRole('button', { name: 'Cambia copertina' }).click();
  await expect(dialog.getByRole('radio', { name: 'Automatica' })).toBeChecked();
  await expect(
    dialog.getByRole('button', { name: 'Copertina creata con l’AI adesso' })
  ).toBeVisible();
  await checkA11y(page);
});

test.describe('provider errors', () => {
  test.use({ expectedErrors: [/status of (429|502)/] });
  test('explains failures, keeps the description and clears the error on input', async ({
    page
  }) => {
    test.setTimeout(90000);
    const { dialog, input, generate, generation, failures } = await setup(page);
    generation.release();
    const cases = [
      [
        'invalid_key',
        'Copertina non creata: la chiave non è valida',
        'Il provider ha rifiutato la chiave API. Controlla la chiave in Impostazioni › AI e servizi. Questa richiesta non è costata niente.'
      ],
      [
        'refused',
        'Copertina non creata: descrizione rifiutata',
        'Il provider non accetta questa descrizione. Cambia le parole che descrivono persone o marchi, poi riprova.'
      ],
      [
        'timeout',
        'Copertina non creata: nessuna risposta',
        'Il provider non ha risposto entro 2 minuti. Riprova tra poco.'
      ],
      [
        'ai_user_limit',
        'Copertina non creata: limite raggiunto',
        'Oggi hai usato tutte le immagini previste. Puoi riprovare domani o chiedere all’amministratore di alzare il limite.'
      ]
    ];
    for (const [reason, title, text] of cases) {
      failures.push(reason);
      await input.fill(draft);
      await generate.click();
      const alert = dialog.getByRole('alert');
      await expect(alert).toContainText(title);
      await expect(alert).toContainText(text);
      await expect(input).toHaveAttribute('aria-invalid', 'true');
      await expect(input).toHaveAccessibleDescription(new RegExp(title));
      await expect(input).toHaveValue(draft);
      await expect(dialog.getByRole('button', { name: 'Riprova' })).toBeEnabled();
      await checkA11y(page);
      await input.fill('Luna');
      await expect(alert).toHaveCount(0);
      await expect(input).not.toHaveAttribute('aria-invalid', 'true');
    }
  });
});
