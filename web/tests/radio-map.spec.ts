import { newUser } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { catalog } from './radio';

// The map of the radio page on the catalog of tests/radio.sql: six stations in Italy,
// France, the United States and Brazil. Each test has a user of its own: "never heard" is per user.
test.use({ locale: 'it-IT' });

test('the map leads from a continent to a city and its stations', async ({ page, browserName }) => {
  await newUser(page, `radio-map-${browserName}`);
  await catalog(page);
  await page.goto('/radio');
  await expect(page.getByRole('heading', { level: 1, name: 'Radio' })).toBeVisible();
  await expect(page.getByText('6 stazioni web in 4 paesi.')).toBeVisible();
  const map = page.getByRole('region', { name: 'Mappa delle radio' });
  const crumbs = page.getByRole('navigation', { name: 'Percorso sulla mappa' });
  const fresh = page.getByRole('region', { name: 'Nuove stazioni da scoprire' });
  await expect(fresh.getByRole('listitem')).toHaveCount(6);
  await expect(map.getByText('Scegli un continente')).toBeVisible();
  await checkA11y(page);

  await map.getByRole('button', { name: 'Europa: 4 stazioni. Apri' }).click();
  await expect(crumbs).toContainText('Europa');
  await expect(map.getByText('Scegli una città')).toBeVisible();
  await map.getByRole('button', { name: 'Roma: 2 stazioni' }).click();
  await expect(crumbs).toContainText('Roma, Italia');
  await expect(map.getByText('2 stazioni in questa città')).toBeVisible();
  const roma = page.getByRole('region', { name: 'Nuove stazioni a Roma' });
  await expect(roma.getByRole('listitem')).toHaveCount(2);
  await expect(roma).toContainText('Roma · Jazz · MP3 128 kbps');
  await checkA11y(page);

  // The genres of the stations shown, "Tutti" first.
  const genres = roma.getByRole('group', { name: 'Filtra per genere' });
  await genres.getByRole('button', { name: 'Rock' }).click();
  await expect(roma.getByRole('listitem')).toHaveCount(1);
  await expect(roma).toContainText('Tevere Rock');
  await genres.getByRole('button', { name: 'Tutti' }).click();
  await expect(roma.getByRole('listitem')).toHaveCount(2);

  // The path goes back a step, the button to the world.
  await crumbs.getByRole('button', { name: 'Europa' }).click();
  await expect(page.getByRole('region', { name: 'Nuove stazioni in Europa' })).toBeVisible();
  await map.getByRole('button', { name: 'Torna alla vista del mondo' }).click();
  await expect(fresh.getByRole('listitem')).toHaveCount(6);
  const zoomOut = map.getByRole('button', { name: 'Riduci lo zoom' });
  await expect(zoomOut).toBeDisabled();

  // The wheel zooms in, the button out.
  await map.hover();
  await page.mouse.wheel(0, -300);
  await expect(zoomOut).toBeEnabled();
  await zoomOut.click();
  await expect(zoomOut).toBeDisabled();
});

test('the lists open the same places from the keyboard', async ({ page, browserName }) => {
  await newUser(page, `radio-list-${browserName}`);
  await catalog(page);
  await page.goto('/radio');
  await page.getByText('Sfoglia come elenco').click();
  const southAmerica = page.getByRole('button', { name: 'Sud America 1' });
  await southAmerica.focus();
  await page.keyboard.press('Enter');
  await expect(southAmerica).toHaveAttribute('aria-expanded', 'true');
  const places = page.getByRole('list', { name: 'Luoghi di Sud America' });
  await places.getByRole('button', { name: 'Rio De Janeiro, Brasile 1' }).focus();
  await page.keyboard.press('Enter');
  const rio = page.getByRole('region', { name: 'Nuove stazioni a Rio De Janeiro' });
  await expect(rio.getByRole('listitem')).toHaveCount(1);
  await expect(rio).toContainText('Samba Rio');
  await checkA11y(page);
});
