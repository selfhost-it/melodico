import { newUser, saveQueue } from './accounts';
import { checkA11y, expect } from './fixtures';
import { trackId } from './library';
import { test } from './music-player';

declare global {
  interface Window {
    albumStarts: { when: number; duration: number }[];
  }
}

test.use({ locale: 'it-IT' });

test('a fresh account plays the restored album on one audio clock', async ({ page }) => {
  await newUser(page, 'album-clock');
  const ids = await Promise.all(
    ['Prima', 'Seconda'].map((title) => trackId(page, title, 'Senza pause'))
  );
  await saveQueue(page, ids);

  // Observe real scheduled starts in the production player without overriding preferences.
  await page.addInitScript(() => {
    const start = AudioBufferSourceNode.prototype.start;
    window.albumStarts = [];
    AudioBufferSourceNode.prototype.start = function (...args) {
      start.apply(this, args);
      const [when, , duration] = args;
      if (when !== undefined && duration !== undefined) window.albumStarts.push({ when, duration });
    };
  });

  await page.goto('/albums');
  const bar = page.getByRole('banner');
  const button = (name: string) => bar.getByRole('button', { name, exact: true });
  await expect(button('Apri il player: Prima')).toBeVisible();
  await button('Riproduci').click();
  await expect(button('Apri il player: Seconda')).toBeVisible({ timeout: 30_000 });
  await expect(button('Pausa')).toBeVisible();
  const starts = await page.evaluate(() => window.albumStarts);
  expect(starts).toHaveLength(2);
  expect(starts[1].when).toBeCloseTo(starts[0].when + starts[0].duration, 6);
  await button('Pausa').click();
  await expect(button('Riproduci')).toBeVisible();
  await checkA11y(page);
});
