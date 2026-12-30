import { checkA11y, expect, test } from './fixtures';
import { covers, makePlaylist, png } from './cover-helpers';
import { draft, setup } from './playlist-cover-ai-fake';

test.use({ locale: 'it-IT' });

// A live update can still be reading the panel when the assertions finish. Let its route
// complete before Playwright disposes the response. A failed test can have unreleased gates.
test.afterEach(async ({ page }, info) => {
  if (info.status === 'passed') await page.unrouteAll({ behavior: 'wait' });
});

test.describe('generation and selection', () => {
  test.describe.configure({ timeout: 90_000 });

  test('suggests, generates, reuses a description and waits for confirmation', async ({ page }) => {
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
    prompt.resolve();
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
    generation.resolve();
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
    // Live updates still need the simulated AI metadata until the save starts.
    // Let the server handle both panel reloads triggered by the save and its event.
    await page.route(`**/api/playlists/${id}/cover`, async (route) => {
      if (route.request().method() === 'PUT') {
        await page.route(`**/api/playlists/${id}/covers`, (read) => read.continue());
      }
      await route.continue();
    });
    await apply.click();
    await expect(dialog).toBeHidden();
    const panel = await covers(page, id);
    expect(panel.cover_id).toBe(panel.images[0].id);
  });

  test('switching to automatic during generation restores the active mosaic', async ({ page }) => {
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
    generation.resolve();
    await expect(dialog.getByRole('button', { name: /Copertina creata con l’AI/ })).toBeVisible();
    await expect(dialog.getByRole('radio', { name: 'Automatica' })).toBeChecked();
    await expect(preview.locator('img')).toHaveCount(4);
  });

  test('returning to AI restores progress and then previews the new cover', async ({ page }) => {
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
    generation.resolve();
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
    const { id, dialog, input, generate } = await setup(page);
    await input.fill(draft);
    const upload = Promise.withResolvers<void>();
    const path = `**/api/playlists/${id}/covers/upload?name=luna.png`;
    await page.route(path, async (route) => {
      await upload.promise;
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
    upload.resolve();
    const saved = dialog.getByRole('button', { name: /Immagine caricata adesso/ });
    await expect(saved).toHaveAttribute('aria-pressed', 'false');
    await expect(generate).toBeEnabled();
    await expect(ai).toBeChecked();
    await expect(input).toHaveValue(draft);
    await expect(dialog.getByText('Nessuna copertina creata.')).toBeVisible();
    await checkA11y(page);
  });

  test('a completed generation preserves the upload selected while waiting', async ({ page }) => {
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
    generation.resolve();
    await expect(dialog.getByRole('button', { name: /Copertina creata con l’AI/ })).toBeVisible();
    await expect(pending).toBeHidden();
    await expect(upload).toBeChecked();
    await expect(preview).toHaveAttribute('src', src!);
    await expect(dialog.getByText(/luna.png/)).toBeVisible();
    await expect(apply).toBeEnabled();
    await checkA11y(page);
  });

  test('the active AI cover keeps its badge over the generation shimmer', async ({ page }) => {
    const { dialog, input, generate, generation } = await setup(page, { activeAi: true });
    const badge = dialog.locator('.preview').getByText('In uso adesso');
    await expect(badge).toBeVisible();
    await input.fill('Una montagna al tramonto.');
    await generate.click();
    const preview = dialog.locator('[aria-busy=true]');
    await expect(preview).toContainText('Creo la copertina…');
    await expect(preview.getByText('In uso adesso')).toBeVisible();
    await checkA11y(page);
    generation.resolve();
    await expect(dialog.getByText('Anteprima · creata adesso')).toBeVisible();
    await expect(badge).toBeHidden();
    await expect(dialog.getByText('In uso', { exact: true })).toBeVisible();
  });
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

test('reopening keeps the new draft and selection while one paid request finishes', async ({
  page
}) => {
  const { dialog, input, generate, generation, sent } = await setup(page);
  await input.fill(draft);
  await generate.click();
  await expect.poll(() => sent.length).toBe(1);
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
  await page.getByRole('button', { name: 'Cambia copertina' }).press('Enter');
  await dialog.getByRole('radio', { name: /Generata con l’AI/ }).press('Space');
  await input.fill('Una nuova idea');
  await expect(dialog.getByRole('button', { name: 'Creo la copertina…' })).toBeDisabled();
  generation.resolve();
  await expect(generate).toBeEnabled();
  await expect(input).toHaveValue('Una nuova idea');
  await expect(dialog.getByRole('button', { name: /Copertina creata con l’AI/ })).toHaveAttribute(
    'aria-pressed',
    'false'
  );
  expect(sent).toHaveLength(1);
  await checkA11y(page);
});

test('pending suggestion stays busy after reopening and leaves the new draft alone', async ({
  page
}) => {
  const { dialog, input, generate, prompt } = await setup(page);
  const started = page.waitForRequest('**/cover/prompt?lang=it');
  const suggest = dialog.getByRole('button', { name: 'Suggerisci' });
  await suggest.click();
  await started;
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
  await page.getByRole('button', { name: 'Cambia copertina' }).click();
  await dialog.getByRole('radio', { name: /Generata con l’AI/ }).click();
  await input.fill('Una nuova idea');
  await expect(dialog.getByRole('button', { name: 'Leggo la playlist…' })).toBeDisabled();
  await expect(generate).toBeDisabled();
  prompt.resolve();
  await expect(suggest).toBeEnabled();
  await expect(generate).toBeEnabled();
  await expect(input).toHaveValue('Una nuova idea');
  await checkA11y(page);
});

test('pending generation follows its playlist across navigation', async ({ page }) => {
  const { id, dialog, input, generate, generation, sent } = await setup(page);
  const second = await makePlaylist(page, 'Seconda');
  await input.fill(draft);
  await generate.click();
  await expect.poll(() => sent.length).toBe(1);
  for (const [name, playlist] of [
    ['Seconda', second],
    ['In macchina', id]
  ] as const) {
    await page.keyboard.press('Escape');
    await expect(dialog).toBeHidden();
    // A shared playlist from another worker can have the same name.
    await page
      .getByRole('link', { name, exact: true })
      .and(page.locator(`[href="/playlists/${playlist}"]`))
      .click();
    await expect(page.getByRole('heading', { name, level: 1 })).toBeVisible();
    await page.getByRole('button', { name: 'Cambia copertina' }).click();
    await dialog.getByRole('radio', { name: /Generata con l’AI/ }).click();
    await input.fill(name);
    if (name === 'Seconda') await expect(generate).toBeEnabled();
  }
  await expect(dialog.getByRole('button', { name: 'Creo la copertina…' })).toBeDisabled();
  generation.resolve();
  await expect(generate).toBeEnabled();
  await expect(input).toHaveValue('In macchina');
  await expect(dialog.getByRole('button', { name: /Copertina creata con l’AI/ })).toHaveAttribute(
    'aria-pressed',
    'false'
  );
  expect(sent).toHaveLength(1);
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
  generation.resolve();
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
  test.describe.configure({ timeout: 90_000 });
  const refused = 'Copertina non creata: descrizione rifiutata';
  const timeout = 'Copertina non creata: nessuna risposta';
  const cases = [
    [
      'invalid_key',
      'Copertina non creata: la chiave non è valida',
      'Il provider ha rifiutato la chiave API. Controlla la chiave in Impostazioni › AI e servizi. Questa richiesta non è costata niente.'
    ],
    [
      'refused',
      refused,
      'Il provider non accetta questa descrizione. Cambia le parole che descrivono persone o marchi, poi riprova.'
    ],
    ['timeout', timeout, 'Il provider non ha risposto entro 2 minuti. Riprova tra poco.'],
    [
      'ai_user_limit',
      'Copertina non creata: limite raggiunto',
      'Oggi hai usato tutte le immagini previste. Puoi riprovare domani o chiedere all’amministratore di alzare il limite.'
    ]
  ] as const;
  for (const [reason, title, text] of cases) {
    test(`${reason} keeps the description and clears the error on input`, async ({ page }) => {
      const { dialog, input, generate, generation, sent } = await setup(page, {
        failures: [reason]
      });
      generation.resolve();
      await input.fill(draft);
      await generate.click();
      const alert = dialog.getByRole('alert');
      await expect(alert).toContainText(title);
      expect(sent).toEqual([{ description: draft }]);
      await expect(alert).toContainText(text);
      await expect(input).toHaveAttribute('aria-invalid', 'true');
      await expect(input).toHaveAccessibleDescription(new RegExp(title));
      await expect(input).toHaveValue(draft);
      await expect(dialog.getByRole('button', { name: 'Riprova' })).toBeEnabled();
      await checkA11y(page);
      await input.fill('Luna');
      await expect(alert).toHaveCount(0);
      await expect(input).not.toHaveAttribute('aria-invalid', 'true');
    });
  }

  test('a retry in the same dialog sends the edited description and replaces refusal with timeout', async ({
    page
  }) => {
    const { dialog, input, generate, generation, sent } = await setup(page, {
      failures: ['refused', 'timeout']
    });
    generation.resolve();
    await input.fill(draft);
    await generate.click();
    const alert = dialog.getByRole('alert');
    await expect(alert).toContainText(refused);
    const description = 'Una luna sul mare.';
    await input.fill(description);
    await expect(alert).toHaveCount(0);
    await expect(generate).toBeEnabled();
    await generate.click();
    await expect(alert).toContainText(timeout);
    await expect(alert).not.toContainText(refused);
    expect(sent).toEqual([{ description: draft }, { description }]);
    await expect(input).toHaveValue(description);
    await expect(input).toHaveAccessibleDescription(new RegExp(timeout));
    await checkA11y(page);
  });
});
