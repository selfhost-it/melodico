import type { Locator } from '@playwright/test';
import { checkA11y, expect, signIn, test } from './fixtures';
import { googleAi, googleImage, googleReplacement, googleText } from './google-ai';

for (const locale of ['it-IT', 'en-US']) {
  test.describe(locale, () => {
    test.use({ locale, expectedErrors: [/status of 502/] });

    test('Google text model disappears from a fresh catalog without changing the saved cover models', async ({
      page
    }) => {
      await signIn(page);
      const ai = await googleAi(page);
      const it = locale === 'it-IT';
      const text = page.getByRole('group', {
        name: it ? 'Descrizione delle copertine' : 'Description of the covers'
      });
      const image = page.getByRole('group', {
        name: it ? 'Immagine delle copertine' : 'Image of the covers'
      });
      const provider = (row: Locator) => row.getByRole('combobox', { name: /^Provider/ });
      const model = (row: Locator) => row.getByRole('combobox', { name: /^Model/ });
      const option = (name: string) => page.getByRole('option', { name, exact: true });
      const pick = async (row: Locator, id: string) => {
        await provider(row).click();
        await option('Google Gemini').click();
        await model(row).click();
        await option(id).click();
        await expect(model(row)).toContainText(id);
      };
      const put = (name: string, model: string) => ({
        method: 'PUT',
        name,
        body: { provider: 'google', model }
      });
      const initial = [put('cover_prompt', googleText), put('cover_image', googleImage)];
      const warning = text.getByRole('status');
      const failed = text.getByText(
        it
          ? /I modelli del provider non si possono leggere/
          : /The models of the provider could not be read/
      );
      await page.goto('/settings/services');
      await pick(text, googleText);
      await pick(image, googleImage);
      await expect.poll(() => ai.writes).toEqual(initial);

      await page.reload();
      await expect(model(image)).toContainText(googleImage);
      await expect(model(text)).toContainText(googleText);
      await model(text).click();
      await expect(option(googleReplacement)).toBeVisible();
      await expect(option(googleText)).toBeVisible();
      await page.keyboard.press('Escape');
      await expect(warning).toHaveCount(0);

      ai.models = null;
      await page.reload();
      await expect(failed).toBeVisible();
      await expect(warning).toHaveCount(0);
      await expect(model(image)).toContainText(googleImage);
      await checkA11y(page);

      ai.models = [googleReplacement];
      await page.reload();
      await model(text).click();
      await expect(option(googleReplacement)).toBeVisible();
      await expect(page.getByRole('option')).toHaveText([googleReplacement]);
      await page.keyboard.press('Escape');
      await expect(model(text)).toContainText(it ? 'Scegli' : 'Pick one');
      await expect(warning).toContainText(googleText);
      await expect(warning).toContainText(it ? 'Scegli un altro modello' : 'Choose another model');
      await expect(failed).toHaveCount(0);
      await expect(model(image)).toContainText(googleImage);
      expect(ai.saved).toEqual({ cover_prompt: googleText, cover_image: googleImage });
      expect(ai.writes).toEqual(initial);
      await checkA11y(page);

      await model(text).click();
      await option(googleReplacement).click();
      await expect(warning).toHaveCount(0);
      await expect(model(text)).toContainText(googleReplacement);
      await page.reload();
      await expect(model(text)).toContainText(googleReplacement);
      await expect(model(image)).toContainText(googleImage);
      expect(ai.saved).toEqual({ cover_prompt: googleReplacement, cover_image: googleImage });

      ai.models = [];
      await page.reload();
      await expect(warning).toContainText(googleReplacement);
      await provider(text).click();
      const off = it ? 'Spenta' : 'Off';
      await option(off).click();
      await expect
        .poll(() => ai.writes)
        .toEqual([
          ...initial,
          put('cover_prompt', googleReplacement),
          { method: 'DELETE', name: 'cover_prompt' }
        ]);
      await page.reload();
      await expect(provider(text)).toContainText(off);
      await expect(warning).toHaveCount(0);
      await expect(model(image)).toContainText(googleImage);
      expect(ai.saved).toEqual({ cover_image: googleImage });

      await provider(text).click();
      await option('Google Gemini').click();
      await expect(warning).toHaveText(
        it
          ? 'Nessun modello di testo disponibile per Google.'
          : 'No Google text models are available.'
      );
      await expect(model(text)).toHaveCount(0);
      expect(ai.saved).toEqual({ cover_image: googleImage });
      await checkA11y(page);
    });
  });
}
