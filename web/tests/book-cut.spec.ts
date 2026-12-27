import type { Audiobook, AudiobookDetail } from '../src/lib/audiobooks/types';
import { mute, newUser } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { countingProxy } from './proxy';

test.use({
  locale: 'it-IT',
  expectedErrors: [
    /^Failed to load resource: (net::ERR_INCOMPLETE_CHUNKED_ENCODING|Connection terminated unexpectedly)$/
  ]
});

// A transcode has no length: one that ended well at the stop of the server would be the end of the book.
for (const { codec, kind, quality, bytes } of [
  // Two or three seconds of audio before the cut.
  { codec: 'MP3', kind: 'mp3_320', quality: 'original', bytes: 90_000 },
  { codec: 'Opus', kind: 'opus_128', quality: '128', bytes: 70_000 }
] as const) {
  test(`a server that restarts during a transcode in ${codec} does not end the book`, async ({
    page,
    browserName,
    baseURL
  }) => {
    // WebKit starts to play Ogg only after more than 200 kB.
    const proxy = await countingProxy(baseURL!, browserName === 'webkit' ? 300_000 : bytes);
    try {
      await newUser(page, 'book-cut', 'user', quality);
      await mute(page, browserName === 'firefox');
      await page.addInitScript(() => {
        // No browser plays the AAC of the book: the server transcodes it.
        const can = HTMLMediaElement.prototype.canPlayType;
        HTMLMediaElement.prototype.canPlayType = function (type) {
          return type.startsWith('audio/mp4') ? '' : can.call(this, type);
        };
        const Original = window.Audio;
        window.Audio = function (src?: string) {
          const audio = new Original(src);
          audio.addEventListener('playing', () => Object.assign(window, { bookAudio: audio }));
          return audio;
        } as unknown as typeof Audio;
      });
      const list = await page.request.get('/api/audiobooks');
      const { items } = (await list.json()) as { items: Audiobook[] };
      const path = '/audiobooks/' + items.find((book) => book.title === 'The Lighthouse')!.id;
      await page.goto(proxy.url + path);
      await page
        .getByRole('button', { name: /^Inizia/ })
        .first()
        .click();
      const played = () =>
        page.evaluate(
          () => (window as Window & { bookAudio?: HTMLAudioElement }).bookAudio?.currentTime ?? 0
        );
      await expect.poll(played).toBeGreaterThan(1.2);
      expect(proxy.log.find((hit) => hit.stream)?.stream).toBe(kind);

      proxy.cut();
      const top = page.getByRole('banner');
      if (browserName === 'chromium') {
        // Chromium asks again, joins the new stream to the bytes it has and plays on.
        await expect.poll(played, { timeout: 15_000 }).toBeGreaterThan(4);
        await top.getByRole('button', { name: 'Pausa', exact: true }).click();
      }
      await expect(top.getByRole('button', { name: 'Riproduci', exact: true })).toBeVisible();
      const progress = async () => {
        const detail = await page.request.get('/api' + path);
        return ((await detail.json()) as AudiobookDetail).book.progress;
      };
      await expect.poll(async () => (await progress())?.position_ms).toBeGreaterThan(500);
      const { position_ms, finished } = (await progress())!;
      // Of 24 seconds. The other browsers stop at the cut.
      expect(position_ms).toBeLessThan(browserName === 'chromium' ? 20_000 : 4000);
      expect(finished).toBe(false);
      await checkA11y(page);
    } finally {
      // The page first: an app left open reconnects to the closed port and logs errors.
      await page.close();
      await proxy.close();
    }
  });
}
