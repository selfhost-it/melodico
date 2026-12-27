import type { Page } from '@playwright/test';
import { mute, newUser, saveQueue, signInAs, titles } from './accounts';
import { checkA11y, expect, test, withinToastLife } from './fixtures';
import { icecast, tone } from './icecast';
import { trackId } from './library';
import { catalog, personalStation } from './radio';

// The player while a station is on air: "Diretta", the title on air from the fake
// Icecast server, the Media Session, previous and next among the favorites, then the music again.
test.use({ locale: 'it-IT' });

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
    await personalStation(page, uno, one.url);
    await personalStation(page, due, two.url);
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
    const pill = top.locator('.pill');
    await expect(pill.getByRole('button')).toHaveCount(2);
    await expect(pill.locator('.fill')).toHaveCount(0);
    await expect(pill.locator('.end')).toHaveText('Diretta');
    await expect(pill.locator('.open')).toHaveAccessibleName(
      `Apri il player: Prima canzone, ${uno}, Diretta`
    );
    await expect(pill.locator('.dot')).toHaveCSS('background-color', 'rgb(255, 90, 78)');
    await expect(pill.locator('.dot')).toHaveCSS('animation-duration', '1.6s');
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
    const next = () => page.keyboard.press('Shift+ArrowRight');
    await next();
    await expect(top.getByText('Altra canzone')).toBeVisible();
    await expect(top.getByText(due)).toBeVisible();
    await next();
    await expect(top.getByText(uno)).toBeVisible();
    await page.keyboard.press('Shift+ArrowLeft');
    await expect(top.getByText(due)).toBeVisible();

    // Stopped, the station gives the island back to the music, where it was.
    await top.getByRole('button', { name: 'Ferma la radio' }).click();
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

test('a station that closes its stream leaves the air with a message; a stop or a change has none', async ({
  page,
  browserName
}) => {
  const [one, two] = await Promise.all([icecast('Prima canzone'), icecast('Altra canzone')]);
  const [uno, due] = [`Uno ${browserName}`, `Due ${browserName}`];
  try {
    await newUser(page, `radio-end-${browserName}`, 'admin');
    await personalStation(page, uno, one.url);
    await personalStation(page, due, two.url);
    await mute(page, browserName === 'firefox');
    await page.goto('/radio');
    const favorites = page.getByRole('list', { name: 'Le tue preferite' });
    await favorites.getByRole('button', { name: `Ascolta ${uno}` }).click();
    const pill = page.getByRole('banner').locator('.pill');
    await expect(pill).toContainText('Prima canzone');
    await page.keyboard.press('Shift+ArrowRight');
    await expect(pill).toContainText('Altra canzone');
    await pill.getByRole('button', { name: 'Ferma la radio' }).click();
    await expect(pill.locator('.end')).toHaveText('Ferma');
    await pill.getByRole('button', { name: 'Ascolta la radio' }).click();
    await expect(pill.locator('.end')).toHaveText('Diretta');
    await expect(pill).toContainText('Altra canzone');
    await expect(page.getByText('non è raggiungibile ora')).toHaveCount(0, withinToastLife);

    // The audio already sent plays to its end first.
    two.end();
    await expect(page.getByText(`${due} non è raggiungibile ora`)).toBeVisible();
    await expect(pill.locator('.end')).toHaveText('Ferma');
    await checkA11y(page);
  } finally {
    await Promise.all([one.close(), two.close()]);
  }
});

test('a station without a title shows its place and stays available after stop', async ({
  page,
  browserName
}) => {
  await newUser(page, `radio-pill-${browserName}`);
  await catalog(page);
  await mute(page, browserName === 'firefox');
  const audio = tone();
  await page.route('**/api/radio/stations/*/stream', (route) =>
    route.fulfill({ body: audio, contentType: 'audio/mpeg' })
  );
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.goto('/radio');
  await page.getByRole('button', { name: 'Ascolta Roma Jazz' }).click();
  const pill = page.locator('header .pill');
  await expect(pill.locator('.open')).toHaveAccessibleName(
    'Apri il player: Roma Jazz, Roma, Italia, Diretta'
  );
  await expect(pill.locator('.text')).toHaveText('Roma Jazz · Roma, Italia');
  await expect(pill.locator('.dot')).toHaveCSS('animation-name', 'none');
  await pill.getByRole('button', { name: 'Ferma la radio' }).click();
  await expect(pill.getByRole('button', { name: 'Ascolta la radio' })).toBeVisible();
  await expect(pill.locator('.end')).toHaveText('Ferma');
  await expect(pill.locator('.open')).toHaveAccessibleName(
    'Apri il player: Roma Jazz, Roma, Italia, Ferma'
  );
  await pill.locator('.open').click();
  await expect(page.getByText('Stream fermo: premi play per tornare in diretta.')).toBeVisible();
  await checkA11y(page);
});
