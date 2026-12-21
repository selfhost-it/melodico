import type { Page } from '@playwright/test';
import type { Audiobook, AudiobookDetail } from '../src/lib/audiobooks/types';
import { mute, newUser } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { hold } from './long-lists';

test.use({ locale: 'it-IT', viewport: { width: 1440, height: 900 } });

async function lighthouse(page: Page, position?: number, role: 'listener' | 'user' = 'user') {
  await newUser(page, 'book-page', role);
  const books = async () =>
    (await (await page.request.get('/api/audiobooks?q=Lighthouse')).json()).items as Audiobook[];
  await expect.poll(async () => (await books()).length).toBe(1);
  const { id } = (await books())[0];
  const path = '/audiobooks/' + id;
  if (position !== undefined) {
    const saved = await page.request.put('/api' + path + '/progress', {
      headers: { 'sec-fetch-site': 'same-origin' },
      data: { position_ms: position }
    });
    expect(saved.ok()).toBe(true);
  }
  await page.goto(path);
  const hero = page.getByRole('region', { name: 'Audiolibro', exact: true });
  await expect(hero.getByRole('heading', { name: 'The Lighthouse' })).toBeVisible();
  return { hero, path };
}

test('the header follows saved, playing, finished and reset states', async ({
  page,
  browserName
}) => {
  await mute(page, browserName === 'firefox');
  const { hero } = await lighthouse(page, 5200);
  const more = hero.getByRole('button', { name: 'Altre azioni per The Lighthouse' });
  const restart = hero.getByRole('button', { name: "Dall'inizio" });
  const progress = hero.getByRole('progressbar');
  await expect(restart).toBeVisible();
  await expect(hero).toContainText('Cap. 6 di 24');
  await more.click();
  await expect(page.getByRole('menuitem', { name: "Azzera l'avanzamento" })).toBeVisible();
  await page.keyboard.press('Escape');
  await checkA11y(page);
  await hero.getByRole('button', { name: 'Riprendi · cap. 6, 0:00' }).click();
  const pause = hero.getByRole('button', { name: 'Pausa', exact: true });
  await expect(pause).toBeVisible();
  await checkA11y(page);
  await pause.click();
  await more.click();
  await page.getByRole('menuitem', { name: 'Segna come finito' }).click();
  await expect(hero.getByRole('button', { name: 'Riascolta' })).toBeVisible();
  await expect(progress).toHaveAttribute('aria-valuenow', '100');
  await expect(progress.locator('span')).toHaveCSS('background-color', 'rgb(138, 138, 147)');
  await expect(restart).toHaveCount(0);
  await checkA11y(page);
  await more.click();
  await page.getByRole('menuitem', { name: 'Segna come da iniziare' }).click();
  await expect(hero.getByRole('button', { name: 'Inizia' })).toBeVisible();
  await expect(restart).toHaveCount(0);
  await more.click();
  await expect(page.getByRole('menuitem', { name: 'Segna come finito' })).toBeVisible();
  await expect(page.getByRole('menuitem', { name: "Azzera l'avanzamento" })).toHaveCount(0);
  await page.keyboard.press('Escape');
  await checkA11y(page);
});

test('the plot and personal actions adapt to screen width and persist across reloads', async ({
  page
}) => {
  const { hero, path } = await lighthouse(page);
  const plot = hero.locator('.plot');
  await expect(plot).toContainText('Nessuna trama nei metadati di questo libro.');
  expect((await plot.boundingBox())!.width).toBe(300);
  await expect(hero.getByRole('heading')).toHaveCSS('font-size', '72px');
  const vote = hero
    .getByRole('group', { name: 'Voto del libro' })
    .getByRole('button', { name: '4 stelle' });
  const heart = hero.getByRole('button', { name: /preferiti/ });
  for (const pressed of [true, false]) {
    for (const [action, button] of [
      ['rating', vote],
      ['favorite', heart]
    ] as const) {
      const saved = page.waitForResponse(
        (r) => r.url().endsWith(path + '/' + action) && r.status() === 204
      );
      await button.click();
      await saved;
    }
    await page.reload();
    await expect(vote).toHaveAttribute('aria-pressed', String(pressed));
    await expect(heart).toHaveAttribute('aria-pressed', String(pressed));
  }
  for (const width of [1000, 390]) {
    await page.setViewportSize({ width, height: 844 });
    await expect
      .poll(() =>
        hero.evaluate(
          (el) =>
            el.querySelector('.plot')!.getBoundingClientRect().top >=
            el.querySelector('.body')!.getBoundingClientRect().bottom - 1
        )
      )
      .toBe(true);
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(
      true
    );
  }
  await checkA11y(page);
});

test('a long plot expands in place and listeners see no rating or heart', async ({ page }) => {
  await page.route(/\/api\/audiobooks\/\d+$/, async (route) => {
    const response = await route.fetch();
    const detail: AudiobookDetail = await response.json();
    detail.book.description = 'The Lighthouse. '.repeat(120);
    detail.book.ambient_color = '#303060';
    await route.fulfill({ response, json: detail });
  });
  const { hero } = await lighthouse(page, undefined, 'listener');
  await expect(hero.locator('.ambient')).toHaveCSS('--ambient', '#303060');
  await expect(hero.getByRole('group', { name: 'Voto del libro' })).toHaveCount(0);
  await expect(hero.getByRole('button', { name: /preferiti/ })).toHaveCount(0);
  const plot = hero.locator('.plot');
  const height = (await plot.boundingBox())!.height;
  await plot.getByRole('button', { name: 'Leggi tutto' }).click();
  await expect(plot.getByRole('button', { name: 'Mostra meno' })).toHaveAttribute(
    'aria-expanded',
    'true'
  );
  expect((await plot.boundingBox())!.height).toBeGreaterThan(height);
  await plot.getByRole('button', { name: 'Mostra meno' }).click();
  await expect(plot.getByRole('button', { name: 'Leggi tutto' })).toHaveAttribute(
    'aria-expanded',
    'false'
  );
});

test.describe('refused rating', () => {
  test.use({ expectedErrors: [/422/] });
  test('restores the previous stars', async ({ page }) => {
    const { hero, path } = await lighthouse(page);
    await page.route('**/api' + path + '/rating', (route) =>
      route.fulfill({
        status: 422,
        json: { error: { code: 'invalid_request', message: 'Rejected' } }
      })
    );
    const vote = hero.getByRole('button', { name: '4 stelle' });
    await vote.click();
    await expect(page.getByText('Modifica non salvata. Riprova.')).toBeVisible();
    await expect(vote).toHaveAttribute('aria-pressed', 'false');
  });
});

test('the detail bar keeps its state between thresholds and returns focus to the header', async ({
  page,
  browserName
}) => {
  await mute(page, browserName === 'firefox');
  const { hero } = await lighthouse(page, 5200);
  const bar = page.locator('.detail-bar');
  const tabs = page.getByRole('tablist', { name: 'Contenuto del libro' });
  const chapters = tabs.getByRole('tab', { name: /Capitoli/ });
  await expect(chapters).toContainText('24');
  await expect(chapters).toHaveCSS('font-size', '30px');
  await expect(bar).toBeHidden();
  await expect(bar).toHaveAttribute('inert', '');
  await expect(bar.getByRole('button')).toHaveCount(0);
  await page.evaluate(() => document.fonts.ready);
  async function scroll(distance: number) {
    await hero.evaluate((el, d) => {
      const edge = document.querySelector('.topbar')!.getBoundingClientRect().bottom;
      window.scrollBy(0, el.getBoundingClientRect().bottom - edge - d);
    }, distance);
    await page.evaluate(
      () =>
        new Promise<void>((resolve) =>
          requestAnimationFrame(() => requestAnimationFrame(() => resolve()))
        )
    );
  }
  await scroll(90);
  await expect(bar).toBeHidden();
  await scroll(70);
  await expect(bar).toBeVisible();
  await expect(bar).toHaveCSS('height', '64px');
  await expect(bar).toContainText('Cap. 6 di 24 · 22%');
  await expect(chapters).toHaveCSS('font-size', '18px');
  await scroll(-180);
  await expect
    .poll(async () => Math.abs((await tabs.boundingBox())!.y - ((await bar.boundingBox())!.y + 68)))
    .toBeLessThan(2);
  await expect(tabs.locator('..')).toHaveCSS('height', '48px');
  await checkA11y(page);
  const beforeMenu = await page.evaluate(() => window.scrollY);
  const more = bar.getByRole('button', { name: /Altre azioni/ });
  await more.click();
  await expect(page.getByRole('menuitem', { name: "Dall'inizio" })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(more).toBeFocused();
  expect(await page.evaluate(() => window.scrollY)).toBe(beforeMenu);
  const heart = bar.getByRole('button', { name: /preferiti/ });
  await heart.click();
  await expect(hero.getByRole('button', { name: /preferiti/ })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  await bar.getByRole('button', { name: /Riprendi/ }).click();
  await bar.getByRole('button', { name: 'Pausa' }).click();
  await heart.focus();
  await scroll(105);
  await expect(bar).toBeVisible();
  await expect(heart).toBeFocused();
  await scroll(115);
  await expect(bar).toBeHidden();
  await expect(hero.getByRole('button', { name: /preferiti/ })).toBeFocused();
  await expect(chapters).toHaveCSS('font-size', '30px');
});

test('direct chapter links, reduced motion and keyboard tabs on a phone', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.setViewportSize({ width: 390, height: 844 });
  const { path } = await lighthouse(page, 5200);
  await page.goto(path + '#capitoli');
  await page.reload();
  const bar = page.locator('.detail-bar');
  await expect(bar).toBeVisible();
  await expect(bar).toHaveCSS('transition-duration', '0s');
  await expect(bar.getByRole('button', { name: /Riprendi/ })).toBeVisible();
  const tab = page.getByRole('tab', { name: /Capitoli/ });
  await expect(tab).toHaveCSS('transition-duration', '0s');
  await expect(tab).toBeInViewport();
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
  await tab.press('ArrowRight');
  await expect(page.getByRole('tab', { name: /Segnalibri/ })).toHaveAttribute(
    'aria-selected',
    'true'
  );
  await expect(page.getByRole('tabpanel', { name: /Segnalibri/ })).toBeVisible();
  await checkA11y(page);
});

test('numbered chapters open around the saved position and expand in either direction', async ({
  page
}) => {
  await lighthouse(page, 6200);
  const table = page.getByRole('table', { name: 'Capitoli' });
  const titles = table.locator('[data-chapter]');
  await expect(titles).toHaveCount(12);
  await expect(titles.first()).toHaveAccessibleName(
    "Ascolta dall'inizio il capitolo 5, già ascoltato"
  );
  await expect(titles.nth(2)).toHaveAccessibleName('Riprendi il capitolo 7, da 0:00');
  await expect(titles.last()).toHaveAccessibleName("Ascolta dall'inizio il capitolo 16");
  await expect(table.locator('.dot').last()).toBeEmpty();
  expect((await table.locator('.dot').last().boundingBox())?.width).toBe(28);
  await expect(page.getByText(/titoli dei capitoli non presenti nel file/)).toBeVisible();
  await checkA11y(page);
  await table.getByRole('button', { name: 'Mostra i 4 capitoli precedenti' }).click();
  await expect(titles).toHaveCount(24);
  await expect(titles.first()).toBeFocused();
  await expect(titles.first()).toHaveText('Capitolo 1');
  await page.reload();
  await table.getByRole('button', { name: 'Mostra gli altri 8 capitoli' }).click();
  await expect(titles.nth(16)).toBeFocused();
  await expect(titles.nth(16)).toHaveText('Capitolo 17');
});

test('named chapters retain their titles and numbers, a single part has no table', async ({
  page
}) => {
  await newUser(page, 'book-titles');
  const data = await (await page.request.get('/api/audiobooks')).json();
  const path = '/audiobooks/' + data.items.find((b: Audiobook) => b.title === 'Crossing').id;
  await page.goto(path);
  const table = page.getByRole('table', { name: 'Capitoli' });
  await expect(
    table.getByRole('button', { name: "Ascolta dall'inizio il capitolo 1: Prologue" })
  ).toHaveText('Prologue');
  await expect(table.locator('.dot')).toHaveText(['1', '2', '3']);
  await page.route('**/api' + path, async (route) => {
    const response = await route.fetch();
    const detail: AudiobookDetail = await response.json();
    detail.chapters = detail.chapters.slice(0, 1);
    detail.book.chapter_count = 1;
    detail.book.duration_ms = detail.chapters[0].end_ms;
    await route.fulfill({ response, json: detail });
  });
  await page.reload();
  await expect(page.getByRole('button', { name: /Tutto il libro/ })).toContainText('0:00 di');
  await expect(table).toHaveCount(0);
});

async function captureCues(page: Page) {
  // Each chapter lasts one second. Record the start before playback can reach its neighbor.
  await page.addInitScript(() => {
    const Original = window.Audio;
    window.Audio = function (src?: string) {
      const audio = new Original(src);
      audio.addEventListener('playing', () => {
        if (audio.src.includes('/audiobooks/')) {
          const offset = Number(new URL(audio.src).searchParams.get('offset'));
          document.body.dataset.cue = String(offset + audio.currentTime);
        }
      });
      return audio;
    } as unknown as typeof Audio;
  });
  return async (seconds: number) =>
    expect
      .poll(() => page.evaluate((at) => Math.abs(Number(document.body.dataset.cue) - at), seconds))
      .toBeLessThan(0.2);
}

test('chapter jumps, undo and restart cue the requested book time', async ({
  page,
  browserName
}) => {
  // Keep chapters 12 and 7 in view across undo. An automatic scroll can put the
  // restart button behind the sticky tabs until the one-second chapter ends.
  await page.setViewportSize({ width: 1440, height: 1440 });
  await mute(page, browserName === 'firefox');
  const cue = await captureCues(page);
  await lighthouse(page, 6300);
  const table = page.getByRole('table', { name: 'Capitoli' });
  await table
    .getByRole('button', { name: "Ascolta dall'inizio il capitolo 12", exact: true })
    .click();
  await cue(11);
  await page.getByRole('button', { name: 'Torna', exact: true }).click();
  await cue(6.3);
  await table.getByRole('button', { name: "Ricomincia il capitolo 7 dall'inizio" }).click();
  await cue(6);
  await table.getByRole('button', { name: /Metti in pausa il capitolo/ }).click();
  await expect(table.getByRole('button', { name: /Riprendi il capitolo/ })).toBeVisible();
});

test('a double click saves one bookmark and subsequent notes stay separate', async ({
  page,
  browserName
}) => {
  await mute(page, browserName === 'firefox');
  const cue = await captureCues(page);
  await lighthouse(page, 6300);
  const tab = page.getByRole('tab', { name: /Segnalibri/ });
  await tab.click();
  const panel = page.getByRole('tabpanel', { name: /Segnalibri/ });
  await expect(panel).toContainText('Nessun segnalibro in questo libro.');
  const add = page.getByRole('button', { name: 'Nuovo segnalibro' });
  const release = await hold(page, '**/bookmarks');
  let posts = 0;
  page.on('request', (r) => {
    if (r.method() === 'POST' && r.url().endsWith('/bookmarks')) posts++;
  });
  await add.dblclick();
  await expect(add).toBeDisabled();
  release();
  await expect(add).toBeEnabled();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(page.getByText('Segnalibro salvato: capitolo 7, 0:00')).toBeVisible();
  const rows = panel.getByRole('listitem');
  await expect(rows).toHaveCount(1);
  expect(posts).toBe(1);
  await expect(rows.first()).toContainText('Cap. 7 · 0:00');
  await expect(rows.first()).toContainText('Capitolo 7');
  await rows.first().getByRole('button', { name: 'Modifica la nota' }).click();
  const note = page.getByRole('dialog').getByRole('textbox');
  await note.fill('Rileggere');
  await note.press('Enter');
  await expect(rows.first()).toContainText('Rileggere');
  await add.click();
  await expect(tab).toContainText('2');
  await expect(rows.last()).toContainText('Senza nota');
  await checkA11y(page);
  await rows.last().getByRole('button', { name: 'Elimina il segnalibro' }).click();
  await expect(rows).toHaveCount(1);
  await page.setViewportSize({ width: 390, height: 844 });
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
  await rows.getByRole('button', { name: /Rileggere/ }).click();
  await cue(6.3);
  const saved = page.waitForRequest((r) => r.method() === 'POST' && r.url().endsWith('/bookmarks'));
  await add.click();
  expect((await saved).postDataJSON().position_ms).toBeGreaterThanOrEqual(6300);
});

test('starting at a later chapter without earlier progress has no return point', async ({
  page,
  browserName
}) => {
  await mute(page, browserName === 'firefox');
  await lighthouse(page);
  const table = page.getByRole('table', { name: 'Capitoli' });
  await table.getByRole('button', { name: "Ascolta dall'inizio il capitolo 5" }).click();
  await expect(table.getByRole('button', { name: /Metti in pausa il capitolo/ })).toBeVisible();
  await expect(page.getByText('Posizione precedente')).toHaveCount(0);
});
