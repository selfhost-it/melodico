import type { Page } from '@playwright/test';
import { mute, newUser, saveQueue, signInAs, titles } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { icecast } from './icecast';
import { trackId } from './library';

// The player while a station is on air: "In diretta", the title on air from the fake
// Icecast server, the Media Session, previous and next among the favorites, then the music again.
test.use({ locale: 'it-IT' });

const origin = { 'sec-fetch-site': 'same-origin' };

/** A personal station of the signed-in admin on `url`, at the end of its favorites. */
async function station(page: Page, name: string, url: string): Promise<void> {
  const made = await page.request.post('/api/radio/custom-stations', {
    data: { name, url, homepage: '' },
    headers: origin
  });
  expect(made.status()).toBe(201);
  const { id } = (await made.json()) as { id: string };
  const favorite = await page.request.put(`/api/radio/favorites/${id}`, { headers: origin });
  expect(favorite.status()).toBe(204);
}

const session = (page: Page) =>
  page.evaluate(() => ({
    title: navigator.mediaSession?.metadata?.title,
    state: navigator.mediaSession?.playbackState
  }));

test('a station plays live in the player, then the music comes back', async ({
  page,
  browserName
}) => {
  const [one, two] = await Promise.all([icecast('Prima canzone'), icecast('Altra canzone')]);
  const [uno, due] = [`Uno ${browserName}`, `Due ${browserName}`];
  try {
    // An admin, as only its personal stations may be on this machine (docs/radio.md).
    const username = await newUser(page, `radio-live-${browserName}`, 'admin');
    const ids = await Promise.all(titles.map((title) => trackId(page, title)));
    await signInAs(page, username);
    await saveQueue(page, ids);
    await station(page, uno, one.url);
    await station(page, due, two.url);
    await mute(page, browserName === 'firefox');
    await page.goto('/radio');
    const top = page.getByRole('banner');
    const music = top.getByRole('button', { name: 'Apri il player: Lungo' });
    await expect(music).toBeVisible();
    const media = await page.evaluate(
      () => 'mediaSession' in navigator && 'MediaMetadata' in window
    );
    if (browserName === 'chromium') expect(media).toBe(true);

    // On air: the island is the station's, with no progress, and the music waits.
    const favorites = page.getByRole('list', { name: 'Le tue preferite' });
    await favorites.getByRole('button', { name: `Ascolta ${uno}` }).click();
    await expect(top.getByText('In diretta')).toBeVisible();
    await expect(top.getByText('Prima canzone')).toBeVisible();
    await expect(top.getByText(uno)).toBeVisible();
    await expect(music).toHaveCount(0);
    if (media)
      await expect.poll(() => session(page)).toEqual({ title: 'Prima canzone', state: 'playing' });
    await checkA11y(page);

    // A new title on air reaches the island and the system.
    one.title = 'Seconda canzone';
    await expect(top.getByText('Seconda canzone')).toBeVisible();
    if (media) await expect.poll(() => session(page)).toMatchObject({ title: 'Seconda canzone' });

    // Next and previous go round the favorites.
    const next = top.getByRole('button', { name: 'Stazione preferita successiva' });
    await next.click();
    await expect(top.getByText('Altra canzone')).toBeVisible();
    await expect(top.getByText(due)).toBeVisible();
    await next.click();
    await expect(top.getByText(uno)).toBeVisible();
    await top.getByRole('button', { name: 'Stazione preferita precedente' }).click();
    await expect(top.getByText(due)).toBeVisible();

    // Stopped, the station gives the island back to the music, where it was.
    await top.getByRole('button', { name: `Ferma ${due}` }).click();
    await expect(music).toBeVisible();
    if (media) await expect.poll(() => session(page)).toEqual({ title: 'Lungo', state: 'paused' });

    // A station stopped as it starts: WebKit admits its play after the stop and puts the system back
    // to "playing" by itself. Svelte renders in microtasks, so no task runs in between.
    await page.evaluate(async (name) => {
      const button = (label: string) =>
        document.querySelector<HTMLButtonElement>(`button[aria-label="${label}"]`);
      button(`Ascolta ${name}`)!.click();
      for (let i = 0; i < 100 && !button(`Ferma ${name}`); i++) await Promise.resolve();
      button(`Ferma ${name}`)!.click();
    }, uno);
    await expect(music).toBeVisible();
    if (media) await expect.poll(() => session(page)).toEqual({ title: 'Lungo', state: 'paused' });
    await top.getByRole('button', { name: 'Riproduci' }).click();
    await expect(top.getByRole('button', { name: 'Pausa' })).toBeVisible();
  } finally {
    await Promise.all([one.close(), two.close()]);
  }
});
