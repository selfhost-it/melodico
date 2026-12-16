import type { Locator, Page } from '@playwright/test';
import { deezerOn, fakeDeezer, fakePreview, found, openPanel } from './deezer-fake';
import { checkA11y, expect, signIn, test } from './fixtures';

// Dialogs with a long content: the title and the buttons stay in view, only the body between them
// scrolls. "Cerca artista" of Artists and the three steps of "Metadati da Deezer", by keyboard, against
// a fake Deezer (tests/deezer-fake.ts). "Due rive" has no cover: its images answer 404.
test.use({ locale: 'it-IT', expectedErrors: [/status of 404/] });

/** Whether `el` is whole on screen and inside `box` (default: the window), without scrolling. */
async function whole(page: Page, el: Locator, box?: Locator, margin = 0): Promise<boolean> {
  const r = (await el.boundingBox())!;
  const vp = page.viewportSize()!;
  const b = box ? (await box.boundingBox())! : { x: 0, y: 0, width: vp.width, height: vp.height };
  return (
    r.x - margin >= Math.max(b.x, 0) - 0.5 &&
    r.y - margin >= Math.max(b.y, 0) - 0.5 &&
    r.x + r.width + margin <= Math.min(b.x + b.width, vp.width) + 0.5 &&
    r.y + r.height + margin <= Math.min(b.y + b.height, vp.height) + 0.5
  );
}

/** The body of `dialog` scrolls down, not sideways: its content is taller than its box, not wider. */
const scrolls = (dialog: Locator) =>
  dialog
    .locator('.dialog-body')
    .evaluate((b) => b.scrollHeight > b.clientHeight && b.scrollWidth <= b.clientWidth);

for (const [width, height] of [
  [1280, 720],
  [390, 844]
]) {
  test.describe(`at ${width}x${height}`, () => {
    test.use({ viewport: { width, height } });

    test('"Cerca artista": the buttons stay in view over many artists', async ({ page }) => {
      await deezerOn(page, true);
      const many = Array.from({ length: 10 }, (_, i) => ({
        id: 40 + i,
        name: `Lena Varo ${i + 1}`,
        albums: i + 1
      }));
      await page.route('**/api/artists/*/deezer/search', (route) =>
        route.fulfill({ json: { query: 'Lena Varo', results: many } })
      );
      await page.route('**/api/deezer/artists/*/picture?**', (route) =>
        route.fulfill({ contentType: 'image/png', path: 'static/icon-192.png' })
      );
      const chosen: unknown[] = [];
      await page.route('**/api/artists/*/image', (route) => {
        chosen.push(route.request().postDataJSON());
        return route.fulfill({ status: 204 });
      });
      await signIn(page);
      await page.goto('/artists?view=grid');
      // The first artist without a picture: on a phone the grid renders only the first rows.
      const open = page.getByRole('button', { name: /^Cerca artista: / }).first();
      const name = (await open.getAttribute('aria-label'))!.replace('Cerca artista: ', '');
      await open.focus();
      await page.keyboard.press('Enter');
      const dialog = page.getByRole('dialog', { name: `Cerca artista: ${name}` });
      const body = dialog.locator('.dialog-body');
      const field = dialog.getByRole('searchbox', { name: 'Nome da cercare su Deezer' });
      await expect(field).toBeFocused();
      await expect(dialog.getByRole('radio')).toHaveCount(10);
      expect(await scrolls(dialog)).toBe(true);
      // The focus ring, 4 px around the field, is whole.
      expect(await whole(page, field, body, 4)).toBe(true);
      const search = dialog.getByRole('button', { name: 'Cerca', exact: true });
      expect(await whole(page, search, body)).toBe(true);
      const use = dialog.getByRole('button', { name: 'Usa questa immagine' });
      for (const el of [
        dialog.getByRole('heading', { name: `Cerca artista: ${name}` }),
        dialog.getByRole('button', { name: 'Chiudi' }),
        dialog.getByRole('button', { name: 'Annulla' }),
        use
      ]) {
        expect(await whole(page, el, dialog)).toBe(true);
      }
      expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBe(0);
      await checkA11y(page);

      // Tab reaches the results, End the last one; the buttons are still there.
      await page.keyboard.press('Tab');
      await page.keyboard.press('Tab');
      await expect(dialog.getByRole('radio').first()).toBeFocused();
      await page.keyboard.press('End');
      await expect(dialog.getByRole('radio').last()).toBeFocused();
      expect(await whole(page, dialog.getByRole('radio').last(), body)).toBe(true);
      expect(await whole(page, use, dialog)).toBe(true);
      await use.focus();
      await page.keyboard.press('Enter');
      await expect(dialog).toBeHidden();
      await expect(page.getByText(`Immagine di ${name} impostata`)).toBeVisible();
      expect(chosen).toEqual([{ deezer_artist_id: 49 }]);
    });

    test('"Cerca metadati": the buttons of steps 1 and 2 stay in view', async ({ page }) => {
      const many = Array.from({ length: 10 }, (_, i) => ({
        ...found[i % 3],
        id: i + 1,
        title: `Due rive ${i + 1}`
      }));
      await fakeDeezer(page, many);
      await fakePreview(page);
      await fakeMatch24(page);
      const panel = await openPanel(page);
      const body = panel.locator('.dialog-body');
      await expect(panel.getByRole('radio')).toHaveCount(10);
      expect(await scrolls(panel)).toBe(true);
      const steps = panel.getByRole('list', { name: 'Passaggi' });
      const field = panel.getByRole('searchbox', { name: 'Parole da cercare su Deezer' });
      expect(await whole(page, field, body, 4)).toBe(true);
      const search = panel.getByRole('button', { name: 'Cerca', exact: true });
      expect(await whole(page, search, body)).toBe(true);
      for (const el of [
        panel.getByRole('heading', { name: 'Metadati da Deezer' }),
        steps,
        panel.getByText('melodico non è affiliato a Deezer.'),
        panel.getByRole('button', { name: 'Annulla' }),
        panel.getByRole('button', { name: 'Continua', exact: true })
      ]) {
        expect(await whole(page, el, panel)).toBe(true);
      }
      expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBe(0);
      await checkA11y(page);

      // The last result, then "Continua" without scrolling back: step 2.
      await page.keyboard.press('Tab');
      await page.keyboard.press('Tab');
      await page.keyboard.press('End');
      await expect(panel.getByRole('radio').last()).toBeFocused();
      await panel.getByRole('button', { name: 'Continua', exact: true }).focus();
      await page.keyboard.press('Enter');
      await expect(panel.getByRole('listitem').filter({ hasText: 'Confronta' })).toHaveAttribute(
        'aria-current',
        'step'
      );
      for (const el of [
        steps,
        panel.getByRole('button', { name: 'Indietro' }),
        panel.getByRole('button', { name: 'Continua: abbina i brani' })
      ]) {
        expect(await whole(page, el, panel)).toBe(true);
      }
      // "Indietro": the result chosen has the focus again, in view in the body.
      await panel.getByRole('button', { name: 'Indietro' }).focus();
      await page.keyboard.press('Enter');
      await expect(panel.getByRole('radio').last()).toBeFocused();
      expect(await whole(page, panel.getByRole('radio').last(), body)).toBe(true);
    });

    test('"Abbina i brani": the buttons stay in view over 24 files', async ({ page }) => {
      await fakeDeezer(page, found);
      await fakePreview(page);
      await fakeMatch24(page);
      const panel = await openPanel(page);
      const body = panel.locator('.dialog-body');
      await expect(panel.getByRole('radio')).toHaveCount(3);
      await panel.getByRole('button', { name: 'Continua', exact: true }).focus();
      await page.keyboard.press('Enter');
      await panel.getByRole('button', { name: 'Continua: abbina i brani' }).focus();
      await page.keyboard.press('Enter');
      const again = panel.getByRole('button', { name: 'Abbina di nuovo in automatico' });
      await expect(again).toBeFocused();
      // The rows come with the match answer, after the focus: wait for the last one.
      await expect(
        panel.getByRole('combobox', { name: /^Brano di Deezer per 24\.flac/ })
      ).toBeVisible();
      expect(await scrolls(panel)).toBe(true);
      expect(await whole(page, again, body, 4)).toBe(true);
      const anyway = panel.getByRole('button', { name: 'Importa comunque' });
      for (const el of [
        panel.getByRole('list', { name: 'Passaggi' }),
        panel.getByRole('button', { name: 'Indietro' }),
        anyway
      ]) {
        expect(await whole(page, el, panel)).toBe(true);
      }
      expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBe(0);

      // The last row is whole at the end of the body, and its menu is not cut by the dialog.
      await body.evaluate((b) => b.scrollTo(0, b.scrollHeight));
      const last = panel.getByRole('combobox', { name: /^Brano di Deezer per 24\.flac/ });
      const row = panel.getByRole('row').last();
      expect(await whole(page, row, body)).toBe(true);
      await last.focus();
      await page.keyboard.press('Enter');
      const menu = page.locator('[role="listbox"][data-state="open"]');
      await expect(menu).toBeVisible();
      expect(await whole(page, menu)).toBe(true);
      await page.keyboard.press('Escape');
      await expect(menu).toHaveCount(0);
      await expect(panel).toBeVisible();

      await anyway.focus();
      await page.keyboard.press('Enter');
      await expect(panel).toBeHidden();
      await expect(page.getByText(/^Metadati( e copertina)? importati da Deezer/)).toBeVisible();
    });
  });
}

/** Answers the matches with 24 files and 24 tracks of Deezer; the last file has none. */
async function fakeMatch24(page: Page): Promise<void> {
  const n = (i: number) => String(i).padStart(2, '0');
  await page.route('**/api/albums/*/deezer/match', (route) =>
    route.fulfill({
      json: {
        deezer_album_id: (route.request().postDataJSON() as { deezer_album_id: number })
          .deezer_album_id,
        files: Array.from({ length: 24 }, (_, i) => ({
          track_id: i + 1,
          name: `${n(i + 1)}.flac`,
          duration: 200 + i,
          deezer_track_id: i < 23 ? 11 + i : null,
          method: i < 23 ? 'same_duration' : 'none'
        })),
        tracks: Array.from({ length: 24 }, (_, i) => ({
          id: 11 + i,
          title: `Brano ${i + 1}`,
          duration: 200 + i,
          disc: 1,
          position: i + 1
        }))
      }
    })
  );
}
