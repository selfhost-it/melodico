import type { Page } from '@playwright/test';
import { checkA11y, expect, serverInfo, signIn, test } from './fixtures';

// "Genera copertina" and "Copertina precedente", in Italian. The test server
// has no AI key, and the binary cannot point a provider at a fake server: the AI answers are made up
// here, as by a fake provider, so nothing leaves the machine. A generated cover is saved on the real
// server, so the page must show it. The server's own route, from the provider's image to the saved
// cover, has its tests with a fake provider in crates/melodico-server/tests/playlist_ai_cover_*.rs.
// "Copertina precedente" runs on the real server.
test.use({ locale: 'it-IT' });

const origin = { 'sec-fetch-site': 'same-origin' };
const draft = 'Cover art for the music playlist "Notte".\nMain genres: Jazz.';
const rules =
  'Aggiunte sempre: immagine quadrata di 1024×1024, senza testo né loghi, senza persone reali.';
const costNote =
  'La chiave è tua, il conto è tuo: i costi delle chiamate sono interamente a carico di chi inserisce la chiave.';
/** A PNG of 1×1 pixel. */
const png =
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==';

/** A new playlist of the admin; resolves its id. */
async function create(page: Page, name: string): Promise<number> {
  const made = await page.request.post('/api/playlists', { data: { name }, headers: origin });
  expect(made.status()).toBe(201);
  return ((await made.json()) as { id: number }).id;
}

/** The kind of the cover of the playlist `id` and whether a previous one can come back. */
async function cover(page: Page, id: number): Promise<[string, boolean]> {
  const playlist = await page.request.get(`/api/playlists/${id}`);
  const body = (await playlist.json()) as { cover_kind: string; has_previous: boolean };
  return [body.cover_kind, body.has_previous];
}

/**
 * The draft of the prompt from the fake AI, and the prompts "Genera" sends, answered `status`; on
 * success the image of the fake provider becomes the cover on the real server, as the server does.
 */
async function fakeAi(page: Page, id: number, status = 204): Promise<unknown[]> {
  const sent: unknown[] = [];
  await page.route(`**/api/playlists/${id}/cover/prompt`, (route) =>
    route.fulfill({ json: { prompt: draft, refined: false } })
  );
  await page.route(`**/api/playlists/${id}/cover/ai`, async (route) => {
    sent.push(route.request().postDataJSON());
    if (status !== 204) {
      return route.fulfill({
        status,
        json: { error: { code: 'ai_user_limit', message: "you reached today's limit" } }
      });
    }
    const saved = await page.request.put(`/api/playlists/${id}/cover`, {
      data: Buffer.from(png, 'base64'),
      headers: { ...origin, 'content-type': 'image/png' }
    });
    expect(saved.status()).toBe(204);
    await route.fulfill({ status });
  });
  return sent;
}

/** Opens "Genera copertina" from the cover menu of the playlist page. */
async function openGenerate(page: Page, id: number) {
  await page.goto(`/playlists/${id}`);
  await page.getByRole('button', { name: 'Copertina' }).click();
  const item = page.getByRole('menuitem', { name: /Genera copertina/ });
  await expect(item).toContainText('La chiave è tua, il conto è tuo.');
  await item.click();
  return page.getByRole('dialog', { name: 'Genera copertina' });
}

test.beforeEach(async ({ page }) => {
  await signIn(page);
});

for (const [what, ai, ai_cover] of [
  ['without the AI', false, false],
  ['without an image model for the covers', true, false]
] as const) {
  test(`${what} the cover menu has no "Genera copertina"`, async ({ page }) => {
    await serverInfo(page, { features: { deezer: false, radio: false, ai, ai_cover } });
    const id = await create(page, 'Senza AI');
    await page.goto(`/playlists/${id}`);
    await page.getByRole('button', { name: 'Copertina' }).click();
    await expect(page.getByRole('menuitem', { name: 'Carica' })).toBeVisible();
    await expect(page.getByRole('menuitem', { name: /Genera copertina/ })).toHaveCount(0);
  });
}

test('the user changes the drafted prompt and generates the cover', async ({ page }) => {
  await serverInfo(page, { features: { deezer: false, radio: false, ai: true, ai_cover: true } });
  const id = await create(page, 'Notte');
  const sent = await fakeAi(page, id);
  const dialog = await openGenerate(page, id);
  const prompt = dialog.getByRole('textbox', { name: "Descrizione dell'immagine" });
  await expect(prompt).toHaveValue(draft);
  await expect(prompt).toHaveAccessibleDescription(`${rules} ${costNote}`);
  await checkA11y(page);

  await prompt.fill('A fox under the northern lights');
  await dialog.getByRole('button', { name: 'Genera' }).click();
  await expect(page.getByText('Copertina generata.')).toBeVisible();
  await expect(dialog).toBeHidden();
  expect(sent).toEqual([{ prompt: 'A fox under the northern lights' }]);
  // The page shows the new cover without a reload.
  const playlist = await page.request.get(`/api/playlists/${id}`);
  const { cover_hash } = (await playlist.json()) as { cover_hash: string };
  expect(cover_hash).toBeTruthy();
  const src = `/api/images/playlist/${id}?size=512&v=${cover_hash}`;
  await expect(page.locator('.art img')).toHaveAttribute('src', src);
});

test.describe('a failed generation', () => {
  // The fake AI answers 429, and the browser reports it.
  test.use({ expectedErrors: [/status of 429/] });

  test('a reached limit shows in the dialog, which stays open', async ({ page }) => {
    await serverInfo(page, { features: { deezer: false, radio: false, ai: true, ai_cover: true } });
    const id = await create(page, 'Limite');
    await fakeAi(page, id, 429);
    const dialog = await openGenerate(page, id);
    await expect(dialog.getByRole('textbox')).toHaveValue(draft);
    await dialog.getByRole('button', { name: 'Genera' }).click();
    await expect(dialog.getByRole('alert')).toHaveText(
      'Hai raggiunto il limite di oggi per questa funzione.'
    );
    await expect(dialog.getByRole('textbox')).toHaveValue(draft);
    await checkA11y(page);
  });
});

test('"Copertina precedente" brings back the cover before the last change, and again', async ({
  page
}) => {
  const id = await create(page, 'Indietro');
  await page.goto(`/playlists/${id}`);
  await page.getByRole('button', { name: 'Copertina' }).click();
  const back = page.getByRole('menuitem', { name: 'Copertina precedente' });
  await expect(back).toHaveAttribute('aria-disabled', 'true');
  await page.keyboard.press('Escape');

  // Uploaded by the page, as "Carica" does.
  const upload = await page.evaluate(
    async ({ id, png }) => {
      const body = Uint8Array.from(atob(png), (c) => c.charCodeAt(0));
      const sent = await fetch(`/api/playlists/${id}/cover`, {
        method: 'PUT',
        body,
        headers: { 'content-type': 'image/png' }
      });
      return sent.status;
    },
    { id, png }
  );
  expect(upload).toBe(204);
  await page.reload();
  await page.getByRole('button', { name: 'Copertina' }).click();
  await expect(back).not.toHaveAttribute('aria-disabled', 'true');
  await checkA11y(page);
  await back.click();
  await expect.poll(() => cover(page, id)).toEqual(['collage', true]);
  await page.getByRole('button', { name: 'Copertina' }).click();
  await back.click();
  await expect.poll(() => cover(page, id)).toEqual(['upload', true]);
});
