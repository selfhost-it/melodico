import type { Page } from '@playwright/test';
import { listener, saveQueue } from './accounts';
import { checkA11y, expect, signIn, test } from './fixtures';

// The keyboard shortcuts of the player and its Media Session, against the test server
// (tests/server.sh), with a user and a queue of its own: Lungo (60 s, no artist), then two short tracks.
test.use({ locale: 'it-IT' });

const session = (page: Page) =>
  page.evaluate(() => ({
    title: navigator.mediaSession?.metadata?.title,
    state: navigator.mediaSession?.playbackState
  }));

test('the shortcuts drive the player outside text fields', async ({ page, browserName }) => {
  await saveQueue(page, await listener(page, `keys-${browserName}`, browserName));
  await page.goto('/albums');
  const top = page.getByRole('banner');
  const opener = top.getByRole('button', { name: 'Apri il player: Lungo' });
  await expect(opener).toBeVisible();
  const media = await page.evaluate(() => 'mediaSession' in navigator && 'MediaMetadata' in window);
  if (browserName === 'chromium') expect(media).toBe(true);
  if (media) await expect.poll(() => session(page)).toEqual({ title: 'Lungo', state: 'paused' });

  // The full player shows what the keys do; the focus leaves it for the page.
  await opener.click();
  const full = page.getByRole('region', { name: 'Player' });
  await expect(full).toBeVisible();
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());

  // Space plays and pauses: the Media Session follows.
  await page.keyboard.press('Space');
  await expect(full.getByText('In riproduzione')).toBeVisible();
  if (media) await expect.poll(() => session(page)).toEqual({ title: 'Lungo', state: 'playing' });
  await page.keyboard.press('Space');
  await expect(full.getByText('In pausa')).toBeVisible();
  if (media) await expect.poll(() => session(page)).toEqual({ title: 'Lungo', state: 'paused' });

  // ±5 s, the volume down twice and up once, mute.
  const progress = full.getByRole('slider', { name: 'Avanzamento' });
  const at = Number((await progress.getAttribute('aria-valuenow')) ?? 0);
  for (const key of ['ArrowRight', 'ArrowRight', 'ArrowLeft']) await page.keyboard.press(key);
  await expect(progress).toHaveAttribute('aria-valuenow', String(at + 5));
  for (const key of ['ArrowDown', 'ArrowDown', 'ArrowUp']) await page.keyboard.press(key);
  await expect(full.getByRole('slider', { name: 'Volume' })).toHaveAttribute(
    'aria-valuetext',
    '90%'
  );
  const muted = full.getByRole('button', { name: 'Muto', exact: true });
  await page.keyboard.press('m');
  await expect(muted).toHaveAttribute('aria-pressed', 'true');

  // Shift+→: the next track, Lungo leaves the island.
  await page.keyboard.press('Shift+ArrowRight');
  await expect(opener).toHaveCount(0);

  // In a text field the keys type.
  await page.keyboard.press('ControlOrMeta+k');
  const search = page.getByRole('combobox', { name: 'Cerca nella libreria' });
  await expect(search).toBeFocused();
  await page.keyboard.type('m ');
  await expect(search).toHaveValue('m ');
  await page.keyboard.press('Escape');
  await expect(search).toBeHidden();
  await expect(muted).toHaveAttribute('aria-pressed', 'true');

  // ? opens the list of the shortcuts.
  await page.keyboard.press('?');
  const help = page.getByRole('dialog', { name: 'Scorciatoie' });
  await expect(help).toBeVisible();
  await expect(help.getByText('Brano precedente o successivo')).toBeVisible();
  await expect(help.getByText('Riproduci o pausa')).toBeVisible();
  await checkA11y(page);
  await page.keyboard.press('Escape');
  await expect(help).toBeHidden();
});

test('"?" on a fresh page shows the focus ring on "Chiudi"', async ({ page }) => {
  await signIn(page);
  await page.goto('/');
  // The app is up: its keys listen.
  await expect(page.getByRole('banner')).toBeVisible();
  await page.keyboard.press('?');
  const close = page
    .getByRole('dialog', { name: 'Scorciatoie' })
    .getByRole('button', { name: 'Chiudi' });
  await expect(close).toBeFocused();
  expect(await close.evaluate((el) => el.matches(':focus-visible'))).toBe(true);
  await expect(close).toHaveCSS('outline-style', 'solid');
});
