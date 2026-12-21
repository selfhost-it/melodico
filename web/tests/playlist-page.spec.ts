import type { Page } from '@playwright/test';
import { newUser } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { tracksWithoutCovers } from './library';

// The page of a manual playlist: its owner, and a user who sees it shared. In Italian.
test.use({ locale: 'it-IT' });

const origin = { 'sec-fetch-site': 'same-origin' };

type Found = { id: number; title: string };

/** `n` tracks of the library with titles of their own. */
async function someTracks(page: Page, n: number): Promise<Found[]> {
  const found = await page.request.get('/api/search?q=a&types=track&limit=50');
  const tracks = ((await found.json()) as { tracks: Found[] }).tracks;
  const unique = tracks.filter((t, i) => tracks.findIndex((u) => u.title === t.title) === i);
  return unique.slice(0, n);
}

/** A manual playlist of the signed-in user with `tracks`; resolves its id. */
async function create(page: Page, name: string, tracks: Found[]): Promise<number> {
  const made = await page.request.post('/api/playlists', { data: { name }, headers: origin });
  expect(made.status()).toBe(201);
  const id = ((await made.json()) as { id: number }).id;
  if (tracks.length) {
    const added = await page.request.post(`/api/playlists/${id}/tracks`, {
      data: { tracks: tracks.map((t) => t.id) },
      headers: origin
    });
    expect(added.ok()).toBe(true);
  }
  return id;
}

type Queue = { track_ids: number[]; current_index: number };

/** Each draw of `Math.random` gives 0.99: "Casuale" starts from the last track. */
async function drawLast(page: Page): Promise<void> {
  await page.addInitScript(() => {
    Math.random = () => 0.99;
  });
}

/** The queue the player saves on the server after `act`. */
async function queued(page: Page, act: () => Promise<void>): Promise<Queue> {
  const saved = page.waitForRequest(
    (r) => r.url().endsWith('/api/me/queue') && r.method() === 'PUT'
  );
  await act();
  return (await saved).postDataJSON() as Queue;
}

/** Runs `act`, which moves a row, and waits until the server took the move. */
async function moves(page: Page, act: () => Promise<void>): Promise<void> {
  const saved = page.waitForResponse(
    (r) => r.url().endsWith('/move') && r.request().method() === 'POST'
  );
  await act();
  expect((await saved).ok()).toBe(true);
}

const table = (page: Page) => page.getByRole('table', { name: 'Brani della playlist' });
const titles = (page: Page) => table(page).locator('[data-index] .name');
const row = (page: Page, title: string) => table(page).getByRole('row').filter({ hasText: title });

test('the owner sees the head and moves the tracks from the menu and the keyboard', async ({
  page
}) => {
  await newUser(page, 'pl-page');
  const [a, b, c] = await someTracks(page, 3);
  const id = await create(page, 'Domenica lenta', [a, b, c]);
  await page.goto(`/playlists/${id}`);
  await expect(page.getByRole('heading', { level: 1, name: 'Domenica lenta' })).toBeVisible();
  await expect(page).toHaveTitle('Domenica lenta – melodico');
  await expect(page.getByText(/^Creata da te · 3 brani · /)).toBeVisible();
  await expect(
    page.getByText('Ordine personalizzato · usa il menu del brano per spostarlo')
  ).toBeVisible();
  await expect(titles(page)).toHaveText([a.title, b.title, c.title]);
  // The cell of the menu takes no style of the menus: the rows fit the table.
  await expect
    .poll(() => table(page).evaluate((t) => t.scrollWidth - t.clientWidth))
    .toBeLessThanOrEqual(0);
  await expect(row(page, a.title).locator('.actions')).toHaveCSS('min-width', /^(0px|auto)$/);
  await checkA11y(page);

  await row(page, a.title)
    .getByRole('button', { name: `Azioni per ${a.title}` })
    .click();
  await expect(page.getByRole('menuitem', { name: 'Sposta su' })).toBeDisabled();
  // Each move waits for the server: the reload at the end must find them all saved.
  await moves(page, () => page.getByRole('menuitem', { name: 'Sposta giù' }).click());
  await expect(titles(page)).toHaveText([b.title, a.title, c.title]);

  await row(page, c.title)
    .getByRole('button', { name: `Azioni per ${c.title}` })
    .click();
  await moves(page, () => page.getByRole('menuitem', { name: 'Sposta in cima' }).click());
  await expect(titles(page)).toHaveText([c.title, b.title, a.title]);

  const menu = row(page, a.title).getByRole('button', { name: `Azioni per ${a.title}` });
  await menu.focus();
  await moves(page, () => page.keyboard.press('Alt+ArrowUp'));
  await expect(titles(page)).toHaveText([c.title, a.title, b.title]);
  await expect(page.getByRole('button', { name: `Azioni per ${a.title}` })).toBeFocused();
  // Down from the menu button too, which then opens no menu.
  await moves(page, () => page.keyboard.press('Alt+ArrowDown'));
  await expect(titles(page)).toHaveText([c.title, b.title, a.title]);
  await expect(page.getByRole('button', { name: `Azioni per ${a.title}` })).toBeFocused();
  await expect(page.getByRole('menu')).toHaveCount(0);

  // The server keeps the order.
  await page.reload();
  await expect(titles(page)).toHaveText([c.title, b.title, a.title]);
});

test('the owner shuffles the playlist, plays a row and plays it all', async ({ page }) => {
  await newUser(page, 'pl-play');
  const tracks = await someTracks(page, 3);
  const ids = tracks.map((t) => t.id);
  const id = await create(page, 'Da sentire', tracks);
  await drawLast(page);
  await page.goto(`/playlists/${id}`);
  const main = page.getByRole('main');
  const at = (i: number) => table(page).locator(`[data-index="${i}"]`);
  // With shuffle on, the queue starts with the track played first, then the others mixed; the
  // short tracks of the test library may have ended since, so the saved current one can be later.
  const first = (queue: Queue) => queue.track_ids[0];

  let queue = await queued(page, () => main.getByRole('button', { name: 'Casuale' }).click());
  expect([...queue.track_ids].sort()).toEqual([...ids].sort());
  expect(first(queue)).toBe(ids[2]);
  await expect(table(page).locator('[aria-current="true"]')).toHaveCount(1);
  await checkA11y(page);

  queue = await queued(page, () =>
    at(1)
      .getByRole('button', { name: `Riproduci ${tracks[1].title}` })
      .click()
  );
  expect(first(queue)).toBe(ids[1]);

  queue = await queued(page, () =>
    main.getByRole('button', { name: 'Riproduci', exact: true }).click()
  );
  expect(first(queue)).toBe(ids[0]);
});

test('the owner takes a track out, takes it back, and drags another', async ({ page }) => {
  await newUser(page, 'pl-remove');
  const [a, b, c] = await someTracks(page, 3);
  const id = await create(page, 'In macchina', [a, b, c]);
  await page.goto(`/playlists/${id}`);
  await row(page, b.title)
    .getByRole('button', { name: `Azioni per ${b.title}` })
    .click();
  await page.getByRole('menuitem', { name: 'Togli dalla playlist' }).click();
  await expect(titles(page)).toHaveText([a.title, c.title]);
  await expect(page.getByText(`«${b.title}» tolto dalla playlist`)).toBeVisible();
  await page.getByRole('button', { name: 'Annulla' }).click();
  await expect(titles(page)).toHaveText([a.title, b.title, c.title]);
  // The toast goes with its button: left there, it covered the last row, the drop target below.
  await expect(page.getByText(`«${b.title}» tolto dalla playlist`)).toBeHidden();

  // Each row shows a small cover, so the three rows fit on the screen.
  await expect(row(page, a.title).locator('.cover')).toHaveCSS('width', '44px');
  // By the titles: the album and artist links of a row are draggable themselves. In steps, so that
  // the drag starts on the first row even when a loaded browser coalesces the mouse moves.
  await row(page, a.title)
    .locator('.name')
    .dragTo(row(page, c.title).locator('.name'), { steps: 10 });
  await expect(titles(page)).toHaveText([b.title, c.title, a.title]);
});

test('the owner adds tracks from the search', async ({ page }) => {
  await newUser(page, 'pl-add');
  const id = await create(page, 'Vuota', []);
  await page.goto(`/playlists/${id}`);
  await expect(page.getByText('La playlist è vuota.')).toBeVisible();
  await page.getByRole('button', { name: 'Aggiungi brani' }).click();
  const dialog = page.getByRole('dialog', { name: 'Aggiungi brani' });
  await dialog.getByRole('searchbox', { name: 'Cerca brani' }).fill('Blu');
  await dialog.getByRole('checkbox', { name: /^Blu/ }).first().check();
  await checkA11y(page);
  await dialog.getByRole('button', { name: 'Aggiungi 1 brano' }).click();
  await expect(page.getByText('1 brano aggiunto a Vuota')).toBeVisible();
  await expect(titles(page)).toHaveText(['Blu']);
});

test.describe('a deleted playlist', () => {
  // Its page asks for it once more, and the server answers 404.
  test.use({ expectedErrors: [/404/] });

  test('the owner shares, renames and deletes the playlist', async ({ page }) => {
    await newUser(page, 'pl-edit');
    const id = await create(page, 'Prima', await tracksWithoutCovers(page, 1));
    await page.goto(`/playlists/${id}`);
    const share = page.getByRole('button', { name: 'Condividi' });
    await expect(share).toHaveAttribute('aria-pressed', 'false');
    await share.click();
    await expect(share).toHaveAttribute('aria-pressed', 'true');
    await expect(page.getByText('«Prima» ora è condivisa con tutti gli utenti')).toBeVisible();

    await page.getByRole('button', { name: 'Azioni', exact: true }).click();
    await page.getByRole('menuitem', { name: 'Rinomina' }).click();
    const rename = page.getByRole('dialog', { name: 'Rinomina' });
    await rename.getByRole('textbox', { name: 'Nome' }).fill('Seconda');
    await rename.getByRole('textbox', { name: 'Descrizione' }).fill('Per le sere lunghe');
    await checkA11y(page);
    await rename.getByRole('button', { name: 'Salva' }).click();
    await expect(page.getByRole('heading', { level: 1, name: 'Seconda' })).toBeVisible();
    await expect(page.getByText('Per le sere lunghe')).toBeVisible();

    await page.getByRole('button', { name: 'Azioni', exact: true }).click();
    await page.getByRole('menuitem', { name: 'Elimina' }).click();
    const confirm = page.getByRole('dialog', { name: 'Eliminare «Seconda»?' });
    await checkA11y(page);
    await confirm.getByRole('button', { name: 'Elimina' }).click();
    await expect(page).toHaveURL(/\/playlists$/);
    await expect(page.getByText('Eliminata «Seconda»')).toBeVisible();
    await page.goto(`/playlists/${id}`);
    await expect(page.getByRole('heading', { level: 1, name: 'Playlist' })).toBeVisible();
    await expect(page.getByText('Pagina non trovata.')).toBeVisible();
  });
});

test('another user sees the shared playlist read-only and saves a copy', async ({
  page,
  browser
}) => {
  await newUser(page, 'pl-sharer');
  const tracks = await tracksWithoutCovers(page, 2);
  const name = `Da condividere ${Date.now()}`;
  const id = await create(page, name, tracks);
  const shared = await page.request.patch(`/api/playlists/${id}`, {
    data: { shared: true },
    headers: origin
  });
  expect(shared.ok()).toBe(true);
  const owner = (
    (await (await page.request.get('/api/auth/me')).json()) as { display_name: string }
  ).display_name;

  const context = await browser.newContext({ locale: 'it-IT' });
  const other = await context.newPage();
  await newUser(other, 'pl-viewer');
  await other.goto(`/playlists/${id}`);
  await expect(other.getByText('Playlist condivisa con te')).toBeVisible();
  await expect(other.getByText(new RegExp(`^di ${owner} · 2 brani · `))).toBeVisible();
  await expect(other.getByText(`Ordine scelto da ${owner}`)).toBeVisible();
  const play = other.getByRole('main').getByRole('button', { name: 'Riproduci', exact: true });
  const queue = await queued(other, () => play.click());
  expect(queue.track_ids).toEqual(tracks.map((t) => t.id));
  await expect(other.getByRole('button', { name: /^Azioni per / })).toHaveCount(0);
  await expect(other.getByRole('button', { name: 'Aggiungi brani' })).toHaveCount(0);
  await expect(other.getByRole('button', { name: 'Condividi' })).toHaveCount(0);
  await checkA11y(other);

  await other.getByRole('button', { name: 'Salva una copia' }).click();
  await expect(other.getByText(`Salvata la copia «${name}»`)).toBeVisible();
  await expect(other).not.toHaveURL(new RegExp(`/playlists/${id}$`));
  await expect(other.getByText(/^Creata da te · 2 brani · /)).toBeVisible();
  await context.close();
});
