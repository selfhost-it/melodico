import type { Page } from '@playwright/test';
import type { Audiobook, AudiobookDetail } from '../src/lib/audiobooks/types';
import { listener, saveQueue } from './accounts';
import { checkA11y, expect, test } from './fixtures';

test.use({ locale: 'it-IT' });

async function open(page: Page, browser: string, title: string, prefs?: Record<string, number>) {
  const ids = await listener(page, 'book-controls', browser);
  await saveQueue(page, ids);
  if (prefs) {
    const saved = await page.request.put('/api/me/prefs', {
      headers: { 'sec-fetch-site': 'same-origin' },
      data: prefs
    });
    expect(saved.status()).toBe(200);
  }
  const list = await page.request.get('/api/audiobooks');
  const { items } = (await list.json()) as { items: Audiobook[] };
  const id = items.find((b) => b.title === title)!.id;
  const path = '/api/audiobooks/' + id;
  const detail = async () => (await (await page.request.get(path)).json()) as AudiobookDetail;
  // Inspect the actual media even when the browser has no Media Session.
  await page.addInitScript(() => {
    const Original = window.Audio;
    window.Audio = function (src?: string) {
      const audio = new Original(src);
      audio.addEventListener('playing', () => {
        if (audio.src.includes('/audiobooks/')) Object.assign(window, { bookAudio: audio });
      });
      return audio;
    } as unknown as typeof Audio;
  });
  await page.goto('/audiobooks/' + id);
  const top = page.getByRole('banner');
  const music = top.getByRole('button', { name: /Apri il player: Lungo/ });
  await expect(music).toBeVisible();
  await page
    .getByRole('button', { name: /^Inizia/ })
    .first()
    .click();
  const opener = top.getByRole('button', { name: new RegExp(`^Apri il player: .+, ${title}$`) });
  await opener.click();
  const panel = page.getByRole('region', { name: 'Player', exact: true });
  const click = (name: string) => panel.getByRole('button', { name, exact: true }).click();
  const saved = async () => (await detail()).book.progress;
  return { detail, panel, click, music, opener, saved };
}

test('book speed, skips, chapter keys, media metadata, resume and return to music', async ({
  page,
  browserName
}) => {
  const { panel, click, opener, music, detail, saved } = await open(
    page,
    browserName,
    'The Lighthouse'
  );
  const speed = panel.getByRole('combobox', { name: 'Velocità di lettura 1×' });
  await speed.click();
  await expect(page.getByRole('option')).toHaveText(['0,8×', '1×', '1,2×', '1,5×', '2×']);
  await page.keyboard.press('Escape');
  await expect(page.getByRole('option')).toHaveCount(0);
  await expect(panel).toBeVisible();
  await speed.click();
  await page.getByRole('option', { name: '1,5×' }).click();
  await expect(panel.getByRole('combobox', { name: 'Velocità di lettura 1,5×' })).toBeVisible();
  await expect
    .poll(() =>
      page.evaluate(() => {
        const audio = (window as Window & { bookAudio?: HTMLAudioElement }).bookAudio;
        return audio && [audio.playbackRate, audio.preservesPitch];
      })
    )
    .toEqual([1.5, true]);
  await click('Pausa');
  await click('Avanti di 30 secondi');
  await expect.poll(async () => (await saved())?.finished).toBe(true);
  await click('Indietro di 15 secondi');
  const { book, chapters } = await detail();
  const at = book.duration_ms - 15000;
  const chapter = chapters.findLast((c) => c.start_ms <= at)!;
  await expect.poll(async () => (await saved())?.position_ms).toBe(at);
  await expect(panel.getByText(chapter.title, { exact: true }).first()).toBeVisible();
  await click('Capitolo successivo');
  await expect.poll(async () => (await saved())?.chapter_idx).toBe(chapter.idx + 1);
  await page.keyboard.press('Shift+ArrowLeft');
  await expect.poll(async () => (await saved())?.position_ms).toBe(chapter.start_ms);
  if (await page.evaluate(() => 'mediaSession' in navigator && 'MediaMetadata' in window)) {
    await expect
      .poll(() => page.evaluate(() => navigator.mediaSession.metadata?.title))
      .toBe(chapter.title);
  }
  await checkA11y(page);
  await panel.getByRole('button', { name: 'Riduci il player' }).press('Escape');
  await expect(opener).toBeFocused();
  await page.reload();
  await page
    .getByRole('button', { name: /^Riprendi/ })
    .first()
    .click();
  await expect(opener).toBeVisible();
  await expect
    .poll(() =>
      page.evaluate(() => {
        const audio = (window as Window & { bookAudio?: HTMLAudioElement }).bookAudio;
        return audio
          ? audio.currentTime + Number(new URL(audio.src).searchParams.get('offset'))
          : 0;
      })
    )
    .toBeGreaterThanOrEqual(chapter.start_ms / 1000 - 0.1);
  await opener.click();
  await expect(panel.getByRole('combobox', { name: 'Velocità di lettura 1,5×' })).toBeVisible();
  await click('Chiudi audiolibro');
  await expect(music).toBeFocused();
  await expect(music).toBeVisible();
  await page.getByRole('banner').getByRole('button', { name: 'Riproduci', exact: true }).click();
  await expect(
    page.getByRole('banner').getByRole('button', { name: 'Pausa', exact: true })
  ).toBeVisible();
});

test('a file boundary keeps the speed and a reload saves the active file', async ({
  page,
  browserName
}) => {
  const { panel, click, detail, saved } = await open(page, browserName, 'Crossing');
  await click('Pausa');
  await panel.getByRole('combobox', { name: 'Velocità di lettura 1×' }).click();
  await page.getByRole('option', { name: '0,8×' }).click();
  const { chapters } = await detail();
  await click('Indietro di 15 secondi');
  await click('Capitolo successivo');
  await expect.poll(async () => (await saved())?.chapter_idx).toBe(1);
  await click('Riproduci');
  await expect
    .poll(() =>
      page.evaluate((file) => {
        const audio = (window as Window & { bookAudio?: HTMLAudioElement }).bookAudio;
        return (
          audio?.src.includes('/files/' + file + '/') &&
          audio.playbackRate === 0.8 &&
          audio.currentTime >= 0.2
        );
      }, chapters[1].file_id)
    )
    .toBe(true);
  await page.reload();
  await expect
    .poll(async () => (await saved())?.position_ms)
    .toBeGreaterThanOrEqual(chapters[1].start_ms + 100);
});

test('the pill and nearby chapters follow playback without closing the panel', async ({
  page,
  browserName
}) => {
  const { panel, click, music, opener, saved, detail } = await open(
    page,
    browserName,
    'The Lighthouse'
  );
  const { book, chapters: all } = await detail();
  await expect(panel.locator('.status')).toHaveText(/Capitolo \d+ di 24/);
  await click('Pausa');
  await click('Avanti di 30 secondi');
  await click('Indietro di 15 secondi');
  await expect(opener).toHaveAccessibleName('Apri il player: Chapter 10, The Lighthouse');
  await expect(opener).toHaveAccessibleDescription('Cap. 10/24');
  await expect(page.locator('.pill .end')).toHaveText('Cap. 10/24');
  await expect(panel.locator('.facts')).toHaveText(/^letto da Mia Vale · M4B · AAC /);
  const cover = opener.locator('.cover');
  await expect(cover).toHaveCSS('width', '24px');
  await expect(cover).toHaveCSS('height', '32px');
  await expect(cover).toHaveCSS('border-radius', '4px');
  await expect(cover).toHaveCSS('overflow', 'hidden');
  await expect(panel.locator('.cover')).toHaveCSS('height', '112px');
  await expect(panel.locator('.status')).toHaveText('In pausa · cap. 10');
  const chapters = panel.locator('.chapter');
  await expect(chapters).toHaveText([/Chapter 9/, /Chapter 10/, /Chapter 11/, /Chapter 12/]);
  await expect(chapters.nth(1)).toHaveAttribute('aria-current', 'true');
  await checkA11y(page);
  const marked = page.waitForResponse(
    (r) => r.url().endsWith('/bookmarks') && r.request().method() === 'POST'
  );
  await click('Segnalibro');
  await expect(page.getByText('Segnalibro salvato: capitolo 10, 0:00').first()).toBeVisible();
  expect(await (await marked).json()).toMatchObject({
    chapter_idx: 9,
    position_ms: book.duration_ms - 15000
  });
  await chapters.nth(3).click();
  await expect.poll(async () => (await saved())?.position_ms).toBe(all[11].start_ms);
  await expect(panel).toBeVisible();
  await expect(panel.locator('.status')).toHaveText(/Capitolo \d+ di 24/);
  await click('Chiudi audiolibro');
  await expect(music).toBeFocused();
  await expect(panel).toHaveCount(0);
  await music.click();
  await expect(panel.getByRole('listitem')).toHaveCount(2);
  await expect(panel.getByRole('slider', { name: 'Avanzamento' })).toHaveAttribute(
    'aria-valuenow',
    '0'
  );
});

test('books keep their initial speed and skip buttons follow preferences', async ({
  page,
  browserName
}) => {
  const { panel, click, saved, opener } = await open(page, browserName, 'The Open Road', {
    book_speed: 1.2,
    book_skip_back: 30,
    book_skip_forward: 60
  });
  const speed = panel.getByRole('combobox', { name: 'Velocità di lettura 1,2×' });
  await expect(speed).toBeVisible();
  await expect
    .poll(() =>
      page.evaluate(
        () => (window as Window & { bookAudio?: HTMLAudioElement }).bookAudio?.playbackRate
      )
    )
    .toBe(1.2);
  await click('Pausa');
  await click('Indietro di 30 secondi');
  const position = () => expect.poll(async () => (await saved())?.position_ms);
  await position().toBe(0);
  await click('Avanti di 60 secondi');
  await position().toBe(60_000);
  await click('Avanti di 60 secondi');
  await position().toBe(120_000);
  await click('Indietro di 30 secondi');
  await position().toBe(90_000);
  await checkA11y(page);
  const url = page.url();
  await page.goto('/settings/preferences');
  await page
    .getByRole('radiogroup', { name: 'Velocità predefinita' })
    .getByRole('radio', { name: '2×', exact: true })
    .check();
  await expect
    .poll(async () => (await page.request.get('/api/me/prefs')).json())
    .toMatchObject({ book_speed: 2 });
  await page.goto(url);
  await expect(page.locator('.hero .caption')).toContainText('a 1,2×');
  await page
    .getByRole('button', { name: /^Riprendi/ })
    .first()
    .click();
  await opener.click();
  await expect(speed).toBeVisible();
});
