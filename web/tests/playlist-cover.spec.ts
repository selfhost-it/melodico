import { newUser } from './accounts';
import { makePlaylist, headers, covers, mosaic, openPanel, png } from './cover-helpers';
import { checkA11y, expect, serverInfo, signIn, test } from './fixtures';

test.use({ locale: 'it-IT' });

test('both entry points, keyboard navigation, uploads, explicit selection and removal', async ({
  page
}) => {
  test.setTimeout(90000);
  await newUser(page, 'covers');
  const id = await makePlaylist(page);
  const dialog = await openPanel(page, id);
  const art = page.getByRole('button', { name: 'Cambia copertina' });
  const automatic = dialog.getByRole('radio', { name: 'Automatica' });
  const upload = dialog.getByRole('radio', { name: 'Carica un’immagine' });
  const apply = dialog.getByRole('button', { name: 'Usa questa copertina' });
  const remove = dialog.getByRole('button', { name: 'Elimina' });
  await expect(automatic).toBeFocused();
  await expect(automatic).toBeChecked();
  await expect(dialog.getByText('In uso adesso')).toBeVisible();
  await expect(dialog.getByText('Questa è già la copertina della playlist.')).toBeVisible();
  await expect(apply).toBeDisabled();
  await checkA11y(page);
  await page.keyboard.press('Escape');
  await expect(art).toBeFocused();
  await page.getByRole('button', { name: 'Azioni', exact: true }).click();
  await page.getByRole('menuitem', { name: 'Cambia copertina' }).click();
  await expect(automatic).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(upload).toBeChecked();
  await expect(apply).toBeDisabled();
  await page.keyboard.press('ArrowUp');
  await expect(automatic).toBeChecked();
  await upload.click();
  const file = dialog.locator('input[type=file]');
  await expect(file).toHaveAttribute('accept', 'image/jpeg,image/png,image/webp');
  await checkA11y(page);
  await file.setInputFiles({ name: 'mare.png', mimeType: 'image/png', buffer: await png(page) });
  const list = dialog.getByRole('list', { name: 'Copertine create' });
  await expect(list.getByRole('button').first()).toHaveAccessibleName('Immagine caricata adesso');
  await expect(dialog.getByText('Anteprima · caricata adesso')).toBeVisible();
  await expect(dialog.getByText(/Immagine caricata: mare.png/)).toBeVisible();
  const original = await covers(page, id);
  expect(original.cover_kind).toBe('collage');
  await expect(apply).toBeEnabled();
  await apply.click();
  await expect(page.getByText('Copertina della playlist aggiornata.')).toBeVisible();
  await expect(art).toBeFocused();
  await expect(art.locator('img')).toHaveAttribute(
    'src',
    `/api/images/playlist/${id}?size=512&v=${original.images[0].hash}`
  );
  await art.click();
  await expect(upload).toBeChecked();
  await expect(list.getByText('In uso')).toBeVisible();
  await expect(remove).toBeDisabled();
  await expect(remove).toHaveAttribute(
    'title',
    'Questa copertina è in uso: scegline un’altra prima di eliminarla'
  );
  await file.setInputFiles({
    name: 'sera.png',
    mimeType: 'image/png',
    buffer: await png(page, 640, '#91164b')
  });
  await expect(list.getByRole('button')).toHaveCount(2);
  await expect(list.getByRole('button').first()).toHaveAttribute('aria-pressed', 'true');
  await checkA11y(page);
  await remove.click();
  await expect(page.getByText('Copertina eliminata.')).toBeVisible();
  await expect(list.getByRole('button')).toHaveCount(1);
  await expect(remove).toBeDisabled();
  await automatic.click();
  await dialog.getByRole('button', { name: 'Annulla' }).click();
  await expect(art).toBeFocused();
  expect((await covers(page, id)).cover_id).toBe(original.images[0].id);
});

test.describe('small upload', () => {
  test.use({ expectedErrors: [/status of 422/] });
  test('rejects short sides without saving an image', async ({ page }) => {
    await newUser(page, 'covers');
    const id = await makePlaylist(page);
    const dialog = await openPanel(page, id);
    await dialog.getByRole('radio', { name: 'Carica un’immagine' }).click();
    await dialog
      .locator('input[type=file]')
      .setInputFiles({ name: 'tiny.png', mimeType: 'image/png', buffer: await png(page, 500) });
    await expect(page.getByText(/Scegli un’immagine JPEG, PNG o WebP di almeno 600/)).toBeVisible();
    expect((await covers(page, id)).images).toHaveLength(0);
    await checkA11y(page);
  });
});

test('automatic preview shows the four albums in a single column layout on a phone', async ({
  page
}) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await newUser(page, 'covers');
  const id = await makePlaylist(page);
  await mosaic(page, id);
  const dialog = await openPanel(page, id);
  const preview = dialog.getByRole('img', { name: /Copertina automatica/ });
  await expect(preview.locator('img')).toHaveCount(4);
  const order = await dialog.evaluate((el) => {
    const body = el.querySelector('.dialog-body')!;
    return {
      fits: body.scrollWidth <= body.clientWidth,
      stacked:
        body.querySelector('h3')!.getBoundingClientRect().top >=
        body.querySelector('[role=radiogroup]')!.getBoundingClientRect().bottom
    };
  });
  expect(order).toEqual({ fits: true, stacked: true });
  await checkA11y(page);
});

for (const admin of [false, true]) {
  test(`old AI images can still be selected without ${admin ? 'a provider' : 'permission'}`, async ({
    page
  }) => {
    await newUser(page, 'covers', admin ? 'admin' : 'user');
    await serverInfo(page, {
      features: { ai: false, ai_cover: false, radio: false, deezer: false }
    });
    const id = await makePlaylist(page);
    const path = `/api/playlists/${id}/covers`;
    const saved = await page.request.post(`${path}/upload`, { data: await png(page), headers });
    expect(saved.status()).toBe(201);
    await page.route(`**${path}`, async (route) => {
      const response = await route.fetch();
      const data = (await response.json()) as Awaited<ReturnType<typeof covers>>;
      data.images[0].source = 'ai';
      data.images[0].description = 'Mare al tramonto';
      await route.fulfill({ response, json: data });
    });
    const dialog = await openPanel(page, id);
    const ai = dialog.getByRole('radio', { name: /Generata con l’AI/ });
    await expect(ai).toBeDisabled();
    await expect(
      dialog.getByText(admin ? /Nessun provider per le immagini/ : /Chiedi all’amministratore/)
    ).toBeVisible();
    const settings = dialog.getByRole('link', { name: /Si attiva/ });
    await expect(settings).toHaveCount(admin ? 1 : 0);
    if (admin) await expect(settings).toHaveAttribute('href', '/settings/services');
    await dialog.getByRole('button', { name: /Copertina creata con l’AI/ }).click();
    await expect(ai).toBeChecked();
    await expect(dialog.getByText(/Mare al tramonto/)).toBeVisible();
    await expect(dialog.getByRole('button', { name: 'Riusa la descrizione' })).toHaveCount(0);
    await checkA11y(page);
    await dialog.getByRole('button', { name: 'Usa questa copertina' }).click();
    await expect(dialog).toBeHidden();
    expect((await covers(page, id)).cover_id).toBeTruthy();
    // A live update may still be reading the panel when Playwright disposes the context.
    await page.unrouteAll({ behavior: 'wait' });
  });
}

test('only admins can edit a cover on a playlist shared by another user', async ({ page }) => {
  await newUser(page, 'shared-cover');
  const id = await makePlaylist(page, 'In comune');
  const path = `/api/playlists/${id}`;
  const response = await page.request.patch(path, { data: { shared: true }, headers });
  expect(response.ok()).toBe(true);
  await newUser(page, 'reader');
  await page.goto(`/playlists/${id}`);
  await expect(page.getByRole('heading', { name: 'In comune' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Cambia copertina' })).toHaveCount(0);
  await newUser(page, 'cover-admin', 'admin');
  const dialog = await openPanel(page, id);
  await expect(dialog).toBeVisible();
  await dialog.getByRole('button', { name: 'Chiudi' }).click();
  await expect(page.getByRole('button', { name: 'Cambia copertina' })).toBeFocused();
});

test.describe('cover costs in English', () => {
  test.use({ locale: 'en-US' });

  test('text AI alone cannot enable image generation', async ({ page }) => {
    await newUser(page, 'cover-costs', 'admin');
    const features = { ai: true, ai_cover: true, radio: false, deezer: false };
    await serverInfo(page, { features });
    const id = await makePlaylist(page);
    const change = page.getByRole('button', { name: 'Change cover' });
    const dialog = page.getByRole('dialog', { name: 'Playlist cover' });
    const ai = dialog.getByRole('radio', { name: /Generated with AI/ });
    await page.goto(`/playlists/${id}`);
    await change.click();
    await ai.click();
    const note = dialog.getByRole('note');
    await expect(note).toContainText('Every “Generate” costs money.');
    await expect(note).toContainText('The cost goes to the holder of the API key');
    await checkA11y(page);

    features.ai_cover = false;
    await page.reload();
    await change.click();
    await expect(ai).toBeDisabled();
    await expect(ai).toHaveAccessibleDescription(/No provider for images/);
    await expect(note).toHaveCount(0);
    await checkA11y(page);
    await dialog.getByRole('link', { name: /Turn it on in Settings/ }).click();
    const costs = page.getByRole('note', { name: 'AI features can cost money' });
    await expect(costs).toContainText('The provider bills the holder of the API key');
    await checkA11y(page);
  });
});

test('revoking AI access closes the editor while keeping uploads available', async ({
  page,
  request
}) => {
  await newUser(page, 'cover-rights', 'admin');
  const me = await (await page.request.get('/api/auth/me')).json();
  await serverInfo(page, { features: { ai: true, ai_cover: true, radio: false, deezer: false } });
  const connected = page.waitForResponse('**/api/events');
  const dialog = await openPanel(page, await makePlaylist(page));
  await connected;
  const ai = dialog.getByRole('radio', { name: /Generata con l’AI/ });
  await ai.click();
  const description = dialog.getByRole('textbox');
  await description.fill('Una strada');
  await signIn({ request });
  const changed = await request.patch('/api/admin/users/' + me.id, {
    headers,
    data: { role: 'user' }
  });
  expect(changed.status()).toBe(204);
  await expect(ai).toBeDisabled();
  await expect(description).toHaveCount(0);
  await expect(dialog.getByRole('radio', { name: 'Carica un’immagine' })).toBeEnabled();
  await checkA11y(page);
});
