import { newUser } from './accounts';
import { headers, makePlaylist, openPanel, png } from './cover-helpers';
import { checkA11y, expect, signIn, test } from './fixtures';

test.use({ locale: 'it-IT' });

for (const change of ['music', 'contribution', 'shared cover', 'own cover']) {
  test(`an open cover panel follows a change of access to ${change}`, async ({ page, request }) => {
    const shared = change === 'shared cover';
    const owner = change === 'own cover';
    await newUser(page, 'cover-owner', owner ? 'admin' : 'user');
    const id = await makePlaylist(page);
    if (shared) {
      const result = await page.request.patch(`/api/playlists/${id}`, {
        headers,
        data: { shared: true }
      });
      expect(result.ok()).toBe(true);
      await newUser(page, 'cover-editor', 'admin');
    }
    const me = await (await page.request.get('/api/auth/me')).json();
    await signIn({ request });
    const connected = page.waitForResponse('**/api/events');
    const dialog = await openPanel(page, id);
    await connected;
    const upload = dialog.getByRole('radio', { name: 'Carica un’immagine' });
    await upload.click();
    if (owner) {
      await dialog.locator('input[type=file]').setInputFiles({
        name: 'mare.png',
        mimeType: 'image/png',
        buffer: await png(page)
      });
      await expect(dialog.getByText(/Immagine caricata: mare.png/)).toBeVisible();
    }
    const denied: string[] = [];
    page.on('response', (response) => {
      if (response.status() === 403) denied.push(new URL(response.url()).pathname);
    });
    const checking = Promise.withResolvers<void>();
    const release = Promise.withResolvers<void>();
    await page.route('**/api/auth/me', async (route) => {
      checking.resolve();
      await release.promise;
      await route.continue();
    });
    const heading = page.getByRole('heading', { name: 'In macchina', level: 1 });
    const edit = page.getByRole('button', { name: 'Cambia copertina' });
    const patch = async (data: object) => {
      const response = await request.patch(`/api/admin/users/${me.id}`, { headers, data });
      expect(response.status()).toBe(204);
    };
    const grant = (music: boolean) => ({ libraries: { music, audiobooks: true, radio: true } });
    try {
      await patch(
        change === 'music'
          ? grant(false)
          : { role: change === 'contribution' ? 'listener' : 'user' }
      );
      await checking.promise;
      await expect(dialog).toBeHidden();
      await expect(heading).toBeHidden();
    } finally {
      release.resolve();
    }
    if (owner) {
      await expect(upload).toBeChecked();
      await expect(dialog.getByText(/Immagine caricata: mare.png/)).toBeVisible();
      await expect(dialog.getByRole('button', { name: 'Usa questa copertina' })).toBeEnabled();
    } else {
      if (change === 'music') {
        await expect(
          page.getByRole('heading', { name: 'Non hai accesso a questa libreria.' })
        ).toBeVisible();
      } else {
        await expect(heading).toBeVisible();
        await expect(page.getByRole('button', { name: 'Aggiungi brani' })).toHaveCount(0);
      }
      await expect(edit).toHaveCount(0);
      await expect(dialog).toHaveCount(0);
      await patch(change === 'music' ? grant(true) : { role: me.role });
      await expect(edit).toBeVisible();
      await expect(dialog).toHaveCount(0);
    }
    expect(denied).toEqual([]);
    await checkA11y(page);
  });
}
