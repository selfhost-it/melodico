import type { Page } from '@playwright/test';
import { mute, newUser, saveQueue, signInAs, titles } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { icecast, tone } from './icecast';
import { trackId } from './library';
import { catalog, chosen, personalStation } from './radio';

// The full player of the radio, opened from the island of a station on air (docs/radio.md, "Player").
test.use({ locale: 'it-IT' });

const opener = (page: Page) =>
  page.getByRole('banner').getByRole('button', { name: /^Apri il player: / });
const panel = (page: Page) => page.getByRole('region', { name: 'Player', exact: true });

test('the full player follows the station on air, then the music comes back', async ({
  page,
  browserName
}) => {
  const [one, two] = await Promise.all([icecast('Nina - Prima canzone'), icecast('Notiziario')]);
  const [uno, due] = [`Uno ${browserName}`, `Due ${browserName}`];
  try {
    // An admin, as only its personal stations may be on this machine (docs/radio.md).
    const username = await newUser(page, `radio-panel-${browserName}`, 'admin');
    const ids = await Promise.all(titles.map((title) => trackId(page, title)));
    await signInAs(page, username);
    await saveQueue(page, ids);
    await personalStation(page, uno, one.url);
    await personalStation(page, due, two.url);
    await mute(page, browserName === 'firefox');
    await page.goto('/radio');
    await page
      .getByRole('list', { name: 'Le tue preferite' })
      .getByRole('button', { name: `Ascolta ${uno}` })
      .click();
    const island = opener(page);
    await expect(island).toHaveAccessibleName(`Apri il player: Prima canzone, ${uno}, Diretta`);
    await expect(island).toHaveAttribute('aria-expanded', 'false');
    const full = panel(page);

    // Enter and Space open it; Escape and its button close it and give the focus back.
    const reduce = full.getByRole('button', { name: 'Riduci il player' });
    await island.focus();
    await page.keyboard.press('Enter');
    await expect(reduce).toBeFocused();
    await page.keyboard.press('Escape');
    await expect(full).toHaveCount(0);
    await expect(island).toBeFocused();
    await page.keyboard.press('Space');
    await expect(reduce).toBeFocused();
    await reduce.click();
    await expect(full).toHaveCount(0);
    await expect(island).toBeFocused();

    // A click opens it; one outside closes it.
    await island.click();
    await expect(full).toBeVisible();
    await page.mouse.click(5, 700);
    await expect(full).toHaveCount(0);
    await island.click();

    // The song on air, and no seek.
    await expect(full.getByText('In diretta')).toBeVisible();
    await expect(full.getByText('Prima canzone', { exact: true })).toBeVisible();
    await expect(full).toHaveCSS('background-image', /linear-gradient/);
    await expect(full.locator('.bar')).toHaveCSS('height', '3px');
    await expect(full.locator('.bar')).toHaveCSS('animation-name', 'none');
    await expect(full.getByText('Nina', { exact: true })).toBeVisible();
    await expect(full.getByText(`su ${uno}`)).toBeVisible();
    await expect(full.getByText('Ascolti da meno di un minuto')).toBeVisible();
    await expect(full.getByRole('slider')).toHaveCount(1);
    await expect(full.getByRole('button', { name: `Togli dai preferiti ${uno}` })).toBeVisible();
    await checkA11y(page);
    one.title = 'Nina - Seconda canzone';
    await expect(full.getByText('Seconda canzone', { exact: true })).toBeVisible();

    const volume = full.getByRole('slider', { name: 'Volume' });
    await volume.focus();
    await page.keyboard.press('ArrowLeft');
    await expect(volume).toHaveAttribute('aria-valuetext', '95%');
    await expect(full.getByText('95%')).toBeVisible();
    // Muted it is 0; the slider turns the sound on again.
    const muted = full.getByRole('button', { name: 'Muto' });
    await muted.click();
    await expect(volume).toHaveAttribute('aria-valuetext', '0%');
    await expect(full.getByText('0%', { exact: true })).toBeVisible();
    await muted.click();
    await expect(full.getByText('95%')).toBeVisible();
    await muted.click();
    await volume.focus();
    await page.keyboard.press('ArrowRight');
    await expect(full.getByText('5%', { exact: true })).toBeVisible();
    await expect(muted).toHaveAttribute('aria-pressed', 'false');

    // Both views keep the last song. The panel also keeps the artist and listening time.
    await full.getByRole('button', { name: 'Ferma la radio' }).click();
    await expect(island).toHaveAccessibleName(`Apri il player: Seconda canzone, ${uno}, Ferma`);
    await expect(full.getByText('Seconda canzone', { exact: true })).toBeVisible();
    await expect(full.getByText('Nina', { exact: true })).toBeVisible();
    await expect(full.getByText(`su ${uno}`)).toBeVisible();
    await expect(full.getByText('Ascolti da meno di un minuto')).toBeVisible();

    // Next keeps it open, on a station whose title names no artist.
    await full.getByRole('button', { name: 'Stazione successiva' }).click();
    await expect(full.getByText('Notiziario', { exact: true })).toBeVisible();
    await expect(full.getByText(`su ${due}`)).toBeVisible();

    // Stopped, it stays open and starts again; closed, the island goes back to the music.
    await full.getByRole('button', { name: 'Ferma la radio' }).click();
    await expect(full.getByText('Notiziario', { exact: true })).toBeVisible();
    await expect(full.getByText(`su ${due}`)).toBeVisible();
    await expect(full.locator('.artist')).toHaveCount(0);
    await expect(full.locator('.dot')).toHaveCSS('background-color', 'rgb(145, 145, 153)');
    await expect(full.locator('.dot')).toHaveCSS('animation-name', 'none');
    await expect(full.locator('.bar')).toHaveCSS('opacity', '0.3');
    await expect(island).toHaveAccessibleName(`Apri il player: Notiziario, ${due}, Ferma`);
    await expect(full.getByText('Ferma', { exact: true })).toBeVisible();
    await checkA11y(page);
    await full.getByRole('button', { name: 'Ascolta la radio' }).click();
    await expect(full.getByText('In diretta')).toBeVisible();
    await full.getByRole('button', { name: 'Ferma la radio' }).click();
    await reduce.click();
    await expect(full).toHaveCount(0);
    const music = page.getByRole('banner').getByRole('button', { name: 'Apri il player: Lungo' });
    await expect(music).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(page.getByRole('region', { name: 'Player', exact: true })).toBeVisible();
  } finally {
    await Promise.all([one.close(), two.close()]);
  }
});

test('on a phone a listener sees where the station is, then finds it on the map', async ({
  page,
  browserName
}) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await newUser(page, `radio-where-${browserName}`, 'listener');
  await catalog(page);
  // The stations of the catalog (tests/radio.sql) lead nowhere: a tone answers instead.
  const audio = tone();
  await page.route('**/api/radio/stations/*/stream', (route) =>
    route.fulfill({ body: audio, contentType: 'audio/mpeg' })
  );
  // Roma is not among the places of Italy with the most stations.
  await page.route(/\/api\/radio\/places\?country=IT$/, async (route) => {
    const response = await route.fetch();
    const places = (await response.json()) as { place: string | null }[];
    await route.fulfill({ response, json: places.filter((p) => p.place !== 'Roma') });
  });
  await mute(page, browserName === 'firefox');
  await page.goto('/radio');
  await page.getByRole('button', { name: 'Ascolta Roma Jazz' }).click();
  await opener(page).click();
  const full = panel(page);
  await expect(full.getByRole('definition')).toHaveText(['Roma · Italia', 'Jazz', 'MP3 128 kbps']);
  // A listener has no favorites.
  await expect(full.getByRole('button', { name: /preferiti/ })).toHaveCount(0);
  const { x, width } = (await full.boundingBox())!;
  expect(x).toBeGreaterThanOrEqual(0);
  expect(x + width).toBeLessThanOrEqual(390);
  await checkA11y(page);

  await full.getByRole('link', { name: 'Mostra Roma Jazz sulla mappa' }).click();
  await expect(page).toHaveURL('/radio?country=IT&place=Roma');
  await expect(full).toHaveCount(0);
  await chosen(page, ['Europa', 'Italia', 'Roma']);
  const map = page.getByRole('region', { name: 'Mappa delle radio' });
  await expect(map).toBeInViewport();
  await expect(map.getByRole('button', { name: 'Roma: 2 stazioni' })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
});
