import { mute, newUser } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { icecast, tone } from './icecast';
import { bar, catalog, chosen } from './radio';

// The search, the favorites, the personal stations and "Sorprendimi" of the radio page.
// The stations of the catalog (tests/radio.sql) lead nowhere: their streams are answered here with a
// tone. A personal station of an admin plays from a fake Icecast server on this machine.
test.use({ locale: 'it-IT' });

test('the search opens a place and the favorites keep their order', async ({
  page,
  browserName
}) => {
  await newUser(page, `radio-fav-${browserName}`);
  await catalog(page);
  await page.goto('/radio');
  const search = page.getByRole('searchbox', { name: 'Cerca un luogo o una stazione' });
  await search.fill('rom');
  const results = page.getByRole('region', { name: 'Risultati per “rom”' });
  await expect(results.getByRole('list', { name: 'Stazioni trovate' })).toContainText('Roma Jazz');
  await checkA11y(page);
  await results.getByRole('button', { name: 'Roma, Italia 2' }).click();
  await expect(search).toHaveValue('');
  await chosen(page, ['Europa', 'Italia', 'Roma']);
  const roma = page.getByRole('region', { name: '2 stazioni in questo luogo' });
  await roma.getByRole('button', { name: 'Aggiungi ai preferiti Roma Jazz' }).click();
  // The heart takes its new name once the favorites reload, which can come before this check.
  await expect(roma.getByRole('button', { name: 'Togli dai preferiti Roma Jazz' })).toHaveAttribute(
    'aria-pressed',
    'true'
  );

  await search.fill('harbor');
  const found = page.getByRole('region', { name: 'Risultati per “harbor”' });
  await found.getByRole('button', { name: 'Aggiungi ai preferiti Harbor FM' }).click();
  const favorites = page.getByRole('region', { name: 'Le tue preferite' });
  await expect(
    favorites.getByRole('list', { name: 'Le tue preferite' }).getByRole('listitem')
  ).toHaveText([/Roma Jazz.*Roma, Italia/, /Harbor FM/]);
  // The play button is a round icon, so the name keeps the card and shows whole; its title holds it.
  const harbor = favorites.getByTitle('Harbor FM', { exact: true });
  await expect(harbor).toHaveText('Harbor FM');
  expect(await harbor.evaluate((e) => e.scrollWidth <= e.clientWidth)).toBe(true);
  await expect(favorites.getByRole('button', { name: 'Ascolta Harbor FM' })).toHaveText('');
  await checkA11y(page);

  await favorites.getByRole('button', { name: 'Gestisci' }).click();
  const dialog = page.getByRole('dialog', { name: 'Gestisci le preferite' });
  await dialog.getByRole('button', { name: 'Sposta su: Harbor FM' }).click();
  await expect(
    favorites.getByRole('list', { name: 'Le tue preferite' }).getByRole('listitem')
  ).toHaveText([/Harbor FM/, /Roma Jazz/]);
  await dialog.getByRole('button', { name: 'Togli dai preferiti Roma Jazz' }).click();
  await expect(
    dialog.getByRole('region', { name: 'Le tue preferite' }).getByRole('listitem')
  ).toHaveCount(1);
  await checkA11y(page);
  await page.keyboard.press('Escape');
  await expect(
    favorites.getByRole('list', { name: 'Le tue preferite' }).getByRole('listitem')
  ).toHaveText([/Harbor FM/]);
});

test('a station plays and stops, and "Sorprendimi" plays one never heard', async ({
  page,
  browserName
}) => {
  await newUser(page, `radio-play-${browserName}`);
  await catalog(page);
  const audio = tone();
  await page.route('**/api/radio/stations/*/stream', (route) =>
    route.fulfill({ body: audio, contentType: 'audio/mpeg' })
  );
  await mute(page, browserName === 'firefox');
  await page.goto('/radio');
  const fresh = page.getByRole('region', { name: '6 stazioni nel mondo' });
  await expect(fresh.getByText('6 stazioni che non hai mai ascoltato')).toBeVisible();
  await fresh.getByRole('button', { name: 'Ascolta Seine Info' }).click();
  const stop = fresh.getByRole('button', { name: 'Ferma Seine Info' });
  await expect(stop).toBeVisible();
  // The line no longer counts the station, whose row stays with its stop button.
  await expect(fresh.getByText('5 stazioni che non hai mai ascoltato')).toBeVisible();
  await expect(fresh.getByRole('listitem')).toHaveCount(6);
  await checkA11y(page);
  await stop.click();
  await expect(fresh.getByRole('button', { name: 'Ascolta Seine Info' })).toBeVisible();

  await page.getByRole('button', { name: 'Sorprendimi' }).click();
  const toast = page.getByText(/^In onda: /);
  await expect(toast).toBeVisible();
  const name = (await toast.textContent())!.replace('In onda: ', '');
  await expect(page.getByRole('button', { name: `Ferma ${name}` }).first()).toBeVisible();
  // Every station of the catalog has a place: the bar shows it.
  await expect(bar(page).getByRole('combobox', { name: /^Luogo/ })).not.toHaveText(
    /Tutti i luoghi/
  );
  await checkA11y(page);
});

test('the player follows the order of the stations on the map', async ({ page, browserName }) => {
  await newUser(page, `radio-order-${browserName}`);
  await catalog(page);
  const audio = tone();
  await page.route('**/api/radio/stations/*/stream', (route) =>
    route.fulfill({ body: audio, contentType: 'audio/mpeg' })
  );
  await mute(page, browserName === 'firefox');
  await page.goto('/radio');
  const fresh = page.getByRole('region', { name: '6 stazioni nel mondo' });
  await fresh.getByRole('button', { name: 'Ascolta Roma Jazz' }).click();
  await page.getByRole('button', { name: /^Apri il player/ }).click();
  const panel = page.locator('#player-panel');
  await panel.getByRole('button', { name: 'Stazione successiva' }).click();
  await expect(panel.locator('.title')).toHaveText('Harbor FM');
  await page.keyboard.press('Shift+ArrowLeft');
  await expect(panel.locator('.title')).toHaveText('Roma Jazz');
  await checkA11y(page);
});

test.describe('personal stations', () => {
  // The server refuses a URL that answers no audio: the browser logs the 422.
  test.use({ expectedErrors: [/status of 422/] });

  test('an admin adds, changes and publishes a personal station', async ({ page, browserName }) => {
    const station = await icecast('Prima canzone');
    // The browsers and the repeats (--repeat-each) share the server, and a published station is
    // everyone's: each run has its own.
    const name = `Casa ${browserName} ${Date.now()}-${test.info().workerIndex}`;
    try {
      await newUser(page, `radio-admin-${browserName}`, 'admin');
      await mute(page, browserName === 'firefox');
      await page.goto('/radio');
      await page.getByRole('button', { name: 'Gestisci' }).click();
      const dialog = page.getByRole('dialog', { name: 'Gestisci le preferite' });

      // A URL that answers no audio is refused with the reason.
      await dialog.getByRole('button', { name: 'Aggiungi una stazione' }).click();
      const add = dialog.getByRole('form', { name: 'Aggiungi una stazione' });
      await add.getByLabel('Nome').fill(name);
      await add.getByLabel('Indirizzo dello stream o della playlist').fill('http://127.0.0.1:9/');
      await add.getByRole('button', { name: 'Salva' }).click();
      await expect(add.getByText('La stazione non risponde con un audio')).toBeVisible();
      await checkA11y(page);
      await add.getByLabel('Indirizzo dello stream o della playlist').fill(station.url);
      await add.getByRole('button', { name: 'Salva' }).click();
      await expect(add).toHaveCount(0);

      await dialog.getByRole('button', { name: `Modifica ${name}` }).click();
      const edit = dialog.getByRole('form', { name: `Modifica ${name}` });
      await edit.getByLabel('Nome').fill(`${name} 2`);
      await edit.getByRole('button', { name: 'Salva' }).click();
      const publish = dialog.getByRole('button', { name: `Pubblica ${name} 2` });
      await expect(publish).toHaveAttribute('aria-pressed', 'false');
      await publish.click();
      await expect(publish).toHaveAttribute('aria-pressed', 'true');
      await expect(
        dialog
          .getByRole('listitem')
          .filter({ hasText: `${name} 2` })
          .getByText('Pubblicata')
      ).toBeVisible();
      await checkA11y(page);
      await page.keyboard.press('Escape');

      // A new station goes to the favorites, and plays from there.
      const favorites = page.getByRole('region', { name: 'Le tue preferite' });
      await expect(
        favorites.getByRole('list', { name: 'Le tue preferite' }).getByRole('listitem')
      ).toHaveText([new RegExp(`${name} 2.*Stazione personale`)]);
      await favorites.getByRole('button', { name: `Ascolta ${name} 2` }).click();
      await expect(favorites.getByRole('button', { name: `Ferma ${name} 2` })).toBeVisible();
    } finally {
      await station.close();
    }
  });
});
