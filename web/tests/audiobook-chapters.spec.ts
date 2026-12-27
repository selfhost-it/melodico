import type { Page } from '@playwright/test';
import type { Audiobook, AudiobookDetail } from '../src/lib/audiobooks/types';
import { mute, newUser } from './accounts';
import { bookView, lighthouse } from './audiobook-fixtures';
import { checkA11y, expect, test, withinToastLife } from './fixtures';
import { hold } from './long-lists';

test.use(bookView);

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

/**
 * Stops the book where it starts to play. Each chapter lasts one second, so on a slow machine the next one would
 * start before the test reads the position or clicks. Returns the check of the position the page asked for: the
 * offset of the stream, and the jump in it.
 */
async function captureCues(page: Page) {
  await page.addInitScript(() => {
    const Original = window.Audio;
    window.Audio = function (src?: string) {
      const audio = new Original(src);
      let jump = 0;
      let playing = false;
      const stop = () => {
        if (!playing || audio.seeking) return;
        audio.playbackRate = 0;
        const offset = Number(new URL(audio.src).searchParams.get('offset'));
        document.body.dataset.cue = String(offset + jump);
      };
      audio.addEventListener('loadstart', () => {
        jump = 0;
        playing = false;
      });
      audio.addEventListener('seeking', () => (jump = audio.currentTime));
      audio.addEventListener('playing', () => {
        playing = audio.src.includes('/audiobooks/');
        stop();
      });
      // WebKit tells "playing" before the jump.
      audio.addEventListener('seeked', stop);
      return audio;
    } as unknown as typeof Audio;
  });
  return async (seconds: number) =>
    expect
      .poll(() => page.evaluate(() => Number(document.body.dataset.cue)))
      .toBeCloseTo(seconds, 1);
}

test('chapter jumps, undo and restart cue the requested book time', async ({
  page,
  browserName
}) => {
  // Keep chapters 12 and 7 in view across undo. An automatic scroll can put the
  // restart button behind the sticky tabs.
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

/** The page of a book that lost the files from the listener's place on, with a bookmark in them. */
async function missingFiles(page: Page) {
  const { hero, path } = await lighthouse(page, 6300);
  const api = '/api' + path;
  const saved = async (): Promise<Audiobook> => (await (await page.request.get(api)).json()).book;
  const { duration_ms } = await saved();
  const marked = await page.request.post(api + '/bookmarks', {
    headers: { 'sec-fetch-site': 'same-origin' },
    data: { position_ms: duration_ms }
  });
  expect(marked.ok()).toBe(true);
  await page.route('**' + api, async (route) => {
    const response = await route.fetch();
    const detail: AudiobookDetail = await response.json();
    detail.book.progress!.position_ms = duration_ms;
    detail.book.progress!.chapter_idx = detail.chapters.length - 1;
    await route.fulfill({ response, json: detail });
  });
  const saves: string[] = [];
  page.on('request', (r) => {
    if (r.url().endsWith('/progress')) saves.push(r.method());
  });
  await page.reload();
  const message = /^Il libro finisce qui, forse perché mancano dei file/;
  await expect(hero.getByText(message)).toBeVisible();
  const told = page.getByRole('status').getByText(message);
  /** Leaving the page saves what is left to save. */
  async function placeKept() {
    await page.reload();
    expect(saves).toEqual([]);
    expect(await saved()).toMatchObject({
      status: 'in_progress',
      progress: { position_ms: 6300 }
    });
  }
  return { hero, told, placeKept };
}

test('resume and a chapter undone leave a place in missing files as it is', async ({
  page,
  browserName
}) => {
  await mute(page, browserName === 'firefox');
  const cue = await captureCues(page);
  const { hero, told, placeKept } = await missingFiles(page);
  const table = page.getByRole('table', { name: 'Capitoli' });
  await expect(table.locator('[aria-current]')).toHaveCount(0);
  await checkA11y(page);
  const resume = hero.getByRole('button', { name: 'Riprendi', exact: true });
  await resume.click();
  await expect(told).toBeVisible();
  await table.getByRole('button', { name: /^Mostra i .* capitoli precedenti$/ }).click();
  await table
    .getByRole('button', { name: "Ascolta dall'inizio il capitolo 1, già ascoltato", exact: true })
    .click();
  await cue(0);
  await expect(resume).toHaveCount(0);
  // Hiding the page saves at once, as a pause does, without using up the 6 s of the undo.
  await page.evaluate(() => dispatchEvent(new Event('pagehide')));
  await page.getByRole('button', { name: 'Torna', exact: true }).click();
  await expect(resume).toBeVisible();
  await placeKept();
});

test('a bookmark in missing files leaves the place as it is', async ({ page }) => {
  const { told, placeKept } = await missingFiles(page);
  await page.getByRole('tab', { name: /Segnalibri/ }).click();
  await page
    .getByRole('tabpanel', { name: /Segnalibri/ })
    .getByRole('button', { name: /^Cap\. 24/ })
    .click();
  await expect(told).toBeVisible();
  await placeKept();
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
  await expect(page.getByText('Posizione precedente')).toHaveCount(0, withinToastLife);
});
