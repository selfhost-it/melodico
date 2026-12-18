import type { Page } from '@playwright/test';
import type { Audiobook, AudiobookDetail } from '../src/lib/audiobooks/types';
import { listener, saveQueue } from './accounts';
import { checkA11y, expect, test } from './fixtures';

test.use({ locale: 'it-IT' });

async function open(page: Page, browser: string, title: string) {
  const ids = await listener(page, 'book-controls', browser);
  await saveQueue(page, ids);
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
  const opener = top.getByRole('button', { name: /Apri il player: Cap\./ });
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
  const speed = panel.getByRole('combobox', { name: 'Velocità di riproduzione' });
  await expect(speed.getByRole('option')).toHaveCount(8);
  await speed.selectOption('1.75');
  await expect
    .poll(() =>
      page.evaluate(() => {
        const audio = (window as Window & { bookAudio?: HTMLAudioElement }).bookAudio;
        return audio && [audio.playbackRate, audio.preservesPitch];
      })
    )
    .toEqual([1.75, true]);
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
  await click('Torna alla musica');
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
  await panel.getByRole('combobox', { name: 'Velocità di riproduzione' }).selectOption('0.75');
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
          audio.playbackRate === 0.75 &&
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
