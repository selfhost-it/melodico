import type { Page } from '@playwright/test';
import { mute, newUser } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { trackId } from './library';

// The Artists page and the page of an artist against the test server
// (tests/server.sh, synthlib "edge"). Lena Varo is the main artist of "Ospiti", where Miro Sol is a
// guest; Eco is only a guest, on "Ogni formato" of Campionario. Each test has a user of its own:
// plays are per user.
test.use({ locale: 'it-IT' });

type Item = {
  id: number;
  title: string;
  album: string;
  duration_ms: number;
  artists: { id: number; name: string }[];
  guests: { id: number; name: string }[];
};

/** The tracks of the library, once the scan has found `title`. */
async function tracks(page: Page, title: string): Promise<Item[]> {
  await trackId(page, title);
  const answer = await page.request.get('/api/tracks?limit=500');
  return ((await answer.json()) as { items: Item[] }).items;
}

/** Records a play of the whole `track` for the user signed in. */
async function played(page: Page, track: Item) {
  const answer = await page.request.post('/api/plays', {
    data: {
      track_id: track.id,
      played_at: Math.floor(Date.now() / 1000) - 60,
      listened_ms: track.duration_ms
    },
    headers: { 'sec-fetch-site': 'same-origin' }
  });
  expect(answer.status()).toBe(204);
}

test('the artists show as a grid or a list, sorted three ways', async ({ page, browserName }) => {
  await newUser(page, `artists-${browserName}`);
  await mute(page, browserName === 'firefox');
  const uno = (await tracks(page, 'Uno')).find((t) => t.album === 'Ospiti')!;
  await played(page, uno);
  await page.goto('/artists');
  await expect(page.getByRole('heading', { level: 1, name: 'Artisti' })).toBeVisible();

  // The most played above every artist, and only the main artists of an album.
  const featured = page.getByRole('region', { name: 'I più ascoltati' });
  await expect(featured.getByRole('link', { name: 'Lena Varo' })).toBeVisible();
  await expect(featured.getByText('1 ascolto ·')).toBeVisible();
  await expect(featured).toContainText('1º');
  const all = page.getByRole('region', { name: 'Tutti gli artisti' });
  await expect(all.getByRole('link', { name: 'Lena Varo' })).toBeVisible();
  await expect(all.getByRole('link', { name: 'Eco', exact: true })).toHaveCount(0);
  await expect(all.getByRole('link', { name: 'Miro Sol' })).toHaveCount(0);
  await checkA11y(page);

  // "Riproduci" sits above the link of the card: it plays and stays on the page.
  const card = featured.getByRole('listitem').filter({ hasText: 'Lena Varo' });
  await card.hover();
  await card.getByRole('button', { name: 'Riproduci Lena Varo' }).click();
  await expect(page.getByRole('button', { name: /^Apri il player/ })).toBeVisible();
  await expect(page).toHaveURL(/\/artists$/);

  // As a list: the picture is missing, so the initials stand for it and the row says so.
  await page.getByRole('button', { name: 'Elenco' }).click();
  const table = all.getByRole('table');
  const lena = table.getByRole('row').filter({ hasText: 'Lena Varo' });
  await expect(lena).toContainText('Nessuna immagine');
  await expect(lena.getByRole('button', { name: 'Riproduci Lena Varo' })).toBeAttached();
  await checkA11y(page);

  // The letter index moves to the first artist of the letter.
  const index = page.getByRole('navigation', { name: 'Vai alla lettera' });
  await index.getByRole('button', { name: 'P', exact: true }).click();
  await expect(table.getByRole('row').filter({ hasText: 'Pittori' }).locator(':focus')).toHaveCount(
    1
  );

  // By plays: the most played first, and no index.
  await page.getByRole('button', { name: 'Più ascoltati' }).click();
  const byPlays = page.getByRole('region', { name: 'Per ascolti' });
  await expect(byPlays.getByRole('row').nth(1)).toContainText('Lena Varo');
  await expect(index).toHaveCount(0);
  await expect(featured).toHaveCount(0);
  await page.getByRole('button', { name: 'Aggiunti di recente' }).click();
  const recent = page.getByRole('region', { name: 'Aggiunti di recente' });
  await expect(recent).toBeVisible();

  // The genre chips: "Tutti" first, then a chip per genre; one keeps the artists of its genre.
  const answer = await page.request.get('/api/artists?limit=500');
  const items = ((await answer.json()) as { items: { name: string; genre: string | null }[] })
    .items;
  const genre = items.find((a) => a.name === 'Lena Varo')!.genre!;
  const genres = page.getByRole('group', { name: 'Filtra per genere' });
  await expect(genres.getByRole('button', { name: /^Tutti/ })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  await genres.getByRole('button', { name: new RegExp(`^${genre}`) }).click();
  await expect(recent).toContainText('Lena Varo');

  // The address keeps the sort, the view and the genre over a reload, as on Albums.
  await expect(page).toHaveURL(
    (url) =>
      url.searchParams.get('sort') === 'added' &&
      url.searchParams.get('view') === 'list' &&
      url.searchParams.get('genre') === genre
  );
  await page.reload();
  await expect(recent).toContainText('Lena Varo');
  const pressed = (name: string | RegExp) => page.getByRole('button', { name, pressed: true });
  await expect(pressed('Aggiunti di recente')).toBeVisible();
  await expect(pressed('Elenco')).toBeVisible();
  await expect(pressed(new RegExp(`^${genre}`))).toBeVisible();
  const others = items.filter((a) => a.genre !== genre).length;
  await expect(recent).toContainText(`${items.length - others} artist`);

  // The view is a preference too: without the address the page opens in it, as on Albums.
  await expect
    .poll(async () => (await page.request.get('/api/me/prefs')).json())
    .toMatchObject({ artist_view: 'list' });
  await page.goto('/artists');
  await expect(pressed('Elenco')).toBeVisible();
  await expect(all.getByRole('table')).toBeVisible();
});

test('the page of an artist shows plays, albums and collaborations', async ({
  page,
  browserName
}) => {
  await newUser(page, `artist-${browserName}`);
  const uno = (await tracks(page, 'Uno')).find((t) => t.album === 'Ospiti')!;
  await played(page, uno);
  await page.goto('/artists');
  // The whole card opens the artist, its picture too: one link, one tab stop.
  const card = page
    .getByRole('region', { name: 'Tutti gli artisti' })
    .getByRole('listitem')
    .filter({ has: page.getByRole('link', { name: 'Lena Varo' }) });
  await expect(card.getByRole('link')).toHaveCount(1);
  await card.click({ position: { x: 30, y: 30 } });

  await expect(page.getByRole('heading', { level: 1, name: 'Lena Varo' })).toBeFocused();
  await expect(page).toHaveTitle('Lena Varo – melodico');
  await expect(page.getByText(/^\d+ album · \d+ brani · \d/)).toBeVisible();
  const stats = page.getByRole('region', { name: 'I tuoi ascolti di questo artista' });
  await expect(stats).toContainText(/Ascolti totali\s*1/);
  await expect(stats).toContainText(/Brano più ascoltato\s*Uno/);
  const top = page.getByRole('region', { name: 'Brani più ascoltati' });
  await expect(top.getByRole('listitem')).toHaveCount(1);
  await expect(top.getByRole('listitem')).toContainText('Uno');
  await expect(top.getByRole('listitem')).toContainText('con Miro Sol');
  const albums = page.getByRole('region', { name: 'Album nella tua libreria' });
  await expect(albums.getByRole('link', { name: 'Ospiti' })).toBeVisible();
  await expect(albums.getByRole('link', { name: 'Generi' })).toBeVisible();
  // Her own track with a guest is a collaboration too.
  const collabs = page.getByRole('region', { name: 'Collaborazioni' });
  await expect(collabs.getByRole('listitem').filter({ hasText: 'Uno' }).first()).toContainText(
    'Con Miro Sol'
  );
  await expect(
    page.getByRole('region', { name: 'Nella tua libreria, stesso genere' })
  ).toBeVisible();
  await checkA11y(page);

  // The shared menu of the artist.
  await page.getByRole('button', { name: 'Altre azioni per Lena Varo' }).click();
  await expect(page.getByRole('menu')).toBeVisible();
  await page.keyboard.press('Escape');

  // "Radio dell’artista" plays the artist radio of today.
  await page.getByRole('button', { name: 'Radio dell’artista' }).click();
  await expect(page.getByRole('button', { name: /^Apri il player/ })).toBeVisible();
  await checkA11y(page);

  // The cover of an album opens it, as its title does.
  await albums
    .getByRole('listitem')
    .filter({ hasText: 'Ospiti' })
    .locator('a[aria-hidden="true"]')
    .click();
  await expect(page.getByRole('heading', { level: 1, name: 'Ospiti' })).toBeVisible();
});

test('the head of a guest counts its own tracks and its guest tracks', async ({
  page,
  browserName
}) => {
  await newUser(page, `guest-own-${browserName}`);
  const miro = (await tracks(page, 'Brina'))
    .flatMap((t) => t.artists)
    .find((a) => a.name === 'Miro Sol')!;
  const answer = await page.request.get(`/api/artists/${miro.id}`);
  const { artist, featured_count } = (await answer.json()) as {
    artist: { track_count: number };
    featured_count: number;
  };
  await page.goto(`/artists/${miro.id}`);
  await expect(page.getByRole('heading', { level: 1, name: 'Miro Sol' })).toBeVisible();
  await expect(
    page.getByText(`${artist.track_count} brani · Ospite in ${featured_count} brani`)
  ).toBeVisible();
  const collabs = page.getByRole('region', { name: 'Collaborazioni' });
  await expect(collabs.getByRole('listitem')).toHaveCount(artist.track_count + featured_count);
});

test('an artist who is only a guest has a page too', async ({ page, browserName }) => {
  await newUser(page, `guest-${browserName}`);
  const eco = (await tracks(page, 'Opus')).flatMap((t) => t.guests).find((a) => a.name === 'Eco')!;
  await page.goto(`/artists/${eco.id}`);
  await expect(page.getByRole('heading', { level: 1, name: 'Eco' })).toBeVisible();
  await expect(page.getByText('Ospite in 12 brani')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Radio dell’artista' })).toHaveCount(0);
  await expect(page.getByText('Non hai ancora ascoltato brani di questo artista.')).toBeVisible();
  await expect(page.getByText('Nessun album di questo artista nella tua libreria.')).toBeVisible();
  const collabs = page.getByRole('region', { name: 'Collaborazioni' });
  await expect(collabs.getByRole('listitem')).toHaveCount(12);
  await expect(collabs.getByRole('listitem').first()).toContainText('Ospite');
  await expect(collabs.getByRole('listitem').first()).toContainText('Campionario · Ogni formato');
  await checkA11y(page);

  // The shared menu queues its collaborations, as "Riproduci" plays them.
  await page.getByRole('button', { name: 'Altre azioni per Eco' }).click();
  await page.getByRole('menuitem', { name: 'Aggiungi alla coda' }).click();
  await expect(page.getByText('Aggiunto alla coda: Eco')).toBeVisible();
});

test.describe('an unknown artist', () => {
  test.use({ expectedErrors: [/status of 404/] });

  test('says it is not in the library', async ({ page, browserName }) => {
    await newUser(page, `unknown-${browserName}`);
    await page.goto('/artists/999999');
    await expect(page.getByRole('heading', { level: 1, name: 'Artista' })).toBeVisible();
    await expect(page.getByText('Artista non trovato')).toBeVisible();
    await checkA11y(page);
  });
});
