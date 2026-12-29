import { newUser } from './accounts';
import { covers, makePlaylist } from './cover-helpers';
import { checkA11y, expect, serverInfo, test, withinToastLife } from './fixtures';
import { googleAi, googleImage, googleReplacement, googleText } from './google-ai';

for (const locale of ['it-IT', 'en-US']) {
  test.describe(locale, () => {
    test.use({ locale, expectedErrors: [/status of 50[24]/] });

    test('Suggest preserves the draft on failure and follows changes to the Google text model', async ({
      page,
      context
    }) => {
      const it = locale === 'it-IT';
      const original = it ? 'Una strada di notte.' : 'A road at night.';
      const refined = it ? 'Luci nella nebbia.' : 'Lights in the fog.';
      const local = it ? 'Copertina per una playlist.' : 'Cover for a playlist.';
      await newUser(page, 'cover-google', 'admin');
      const id = await makePlaylist(page);
      const settings = await context.newPage();
      const ai = await googleAi(settings, { cover_prompt: googleText, cover_image: googleImage });
      ai.models = [googleReplacement];
      await serverInfo(page, {
        features: { ai: true, ai_cover: true, radio: false, deezer: false }
      });

      // The replacement model times out once before returning a suggestion.
      let slow = true;
      // Block any unexpected write, including generation or applying a cover.
      const cover = `/api/playlists/${id}/cover`;
      const writes: string[] = [];
      const suggestRequest = `POST ${cover}/prompt?lang=${it ? 'it' : 'en'}`;
      await page.route(
        (url) => url.pathname.startsWith(cover),
        (route) => {
          const request = route.request();
          if (request.method() === 'GET') return route.continue();
          const url = new URL(request.url());
          const write = `${request.method()} ${url.pathname}${url.search}`;
          writes.push(write);
          if (write !== suggestRequest) return route.abort();
          if (ai.saved.cover_prompt === googleText) {
            return route.fulfill({
              status: 502,
              json: {
                error: {
                  code: 'provider_error',
                  message: 'failed',
                  details: { reason: 'provider' }
                }
              }
            });
          }
          if (ai.saved.cover_prompt === googleReplacement) {
            if (slow) {
              slow = false;
              return route.fulfill({
                status: 504,
                json: { error: { code: 'timeout', message: 'Gateway Timeout' } }
              });
            }
            return route.fulfill({ json: { prompt: refined, refined: true } });
          }
          if (!ai.saved.cover_prompt)
            return route.fulfill({ json: { prompt: local, refined: false } });
          return route.abort();
        }
      );

      await page.bringToFront();
      await page.goto(`/playlists/${id}`);
      await page.getByRole('button', { name: it ? 'Cambia copertina' : 'Change cover' }).click();
      const dialog = page.getByRole('dialog', {
        name: it ? 'Copertina della playlist' : 'Playlist cover'
      });
      await dialog
        .getByRole('radio', { name: it ? /Generata con l’AI/ : /Generated with AI/ })
        .click();
      const input = dialog.getByRole('textbox', {
        name: it ? 'Descrizione dell’immagine' : 'Image description'
      });
      const suggest = dialog.getByRole('button', {
        name: it ? 'Suggerisci' : 'Suggest',
        exact: true
      });
      const generate = dialog.getByRole('button', {
        name: it ? 'Genera' : 'Generate',
        exact: true
      });
      const apply = dialog.getByRole('button', {
        name: it ? 'Usa questa copertina' : 'Use this cover'
      });
      await input.fill(original);
      await suggest.click();
      const error = it
        ? 'Il provider AI non ha risposto come previsto.'
        : 'The AI provider did not answer as expected.';
      await expect(page.getByText(error, { exact: true })).toBeVisible(withinToastLife);
      await expect(input).toHaveValue(original);
      await expect(suggest).toBeEnabled();
      await expect(generate).toBeEnabled();
      await expect(apply).toBeDisabled();
      expect(writes).toEqual([suggestRequest]);
      await checkA11y(page);

      // Change settings in a second tab so the same editor and draft stay open.
      await settings.bringToFront();
      await settings.goto('/settings/services');
      const text = settings.getByRole('group', {
        name: it ? 'Descrizione delle copertine' : 'Description of the covers'
      });
      const image = settings.getByRole('group', {
        name: it ? 'Immagine delle copertine' : 'Image of the covers'
      });
      await expect(text.getByRole('status')).toContainText(googleText);
      const model = text.getByRole('combobox', { name: /^Model/ });
      await model.click();
      await settings.getByRole('option', { name: googleReplacement, exact: true }).click();
      await expect(text.getByRole('status')).toHaveCount(0);
      await expect(model).toContainText(googleReplacement);
      await expect(image.getByRole('combobox', { name: /^Model/ })).toContainText(googleImage);
      await page.bringToFront();
      await expect(input).toHaveValue(original);
      await suggest.click();
      const timeout = it
        ? 'Tempo scaduto. Il testo è rimasto invariato. Puoi riprovare.'
        : 'The suggestion timed out. Your text is unchanged. Try again.';
      await expect(page.getByText(timeout, { exact: true })).toBeVisible(withinToastLife);
      await expect(input).toHaveValue(original);
      await expect(suggest).toBeEnabled();
      await expect(generate).toBeEnabled();
      await expect(apply).toBeDisabled();
      await suggest.click();
      await expect(input).toHaveValue(refined);
      const again = dialog.getByRole('button', {
        name: it ? 'Un’altra proposta' : 'Another suggestion'
      });
      await expect(again).toBeEnabled();
      await expect(generate).toBeEnabled();
      await expect(apply).toBeDisabled();
      await checkA11y(page);

      await settings.bringToFront();
      await text.getByRole('combobox', { name: /^Provider/ }).click();
      await settings.getByRole('option', { name: it ? 'Spenta' : 'Off', exact: true }).click();
      await expect.poll(() => ai.saved).toEqual({ cover_image: googleImage });
      await expect(image.getByRole('combobox', { name: /^Model/ })).toContainText(googleImage);
      await page.bringToFront();
      await again.click();
      await expect(input).toHaveValue(local);
      await expect(generate).toBeEnabled();
      await expect(apply).toBeDisabled();
      await checkA11y(page);
      await page.keyboard.press('Escape');
      await expect(dialog).toBeHidden();
      expect(writes).toEqual(Array(4).fill(suggestRequest));
      expect(await covers(page, id)).toMatchObject({
        cover_kind: 'collage',
        cover_id: null,
        images: []
      });
    });
  });
}
