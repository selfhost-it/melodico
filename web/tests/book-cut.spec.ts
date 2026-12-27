import type { Audiobook, AudiobookDetail } from '../src/lib/audiobooks/types';
import { mute, newUser } from './accounts';
import { watchBookAudio } from './audiobook-fixtures';
import { checkA11y, expect, test } from './fixtures';
import { countingProxy } from './proxy';

test.use({
  locale: 'it-IT',
  expectedErrors: [
    /^Failed to load resource: |establish a connection to the server at \S+\/api\/events/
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
      });
      const { read, arm } = await watchBookAudio(page);
      const list = await page.request.get('/api/audiobooks');
      const { items } = (await list.json()) as { items: Audiobook[] };
      const path = '/audiobooks/' + items.find((book) => book.title === 'The Lighthouse')!.id;
      await page.goto(proxy.url + path);
      await page
        .getByRole('button', { name: /^Inizia/ })
        .first()
        .click();
      await expect.poll(async () => (await read()).heard).toBeGreaterThan(1.2);
      expect(proxy.log.find((hit) => hit.stream)?.stream).toBe(kind);

      proxy.network(false);
      await page.context().setOffline(true);
      const resumed = await arm(true);
      const top = page.getByRole('banner');
      await expect(top.getByRole('button', { name: 'Pausa', exact: true })).toBeVisible();
      proxy.network(true);
      await page.context().setOffline(false);
      const at = await resumed();
      await expect.poll(async () => (await read()).time).toBeGreaterThan(0.5);
      await top.getByRole('button', { name: 'Pausa', exact: true }).click();
      await expect(top.getByRole('button', { name: 'Riproduci', exact: true })).toBeVisible();
      const progress = async () => {
        const detail = await page.request.get('/api' + path);
        return ((await detail.json()) as AudiobookDetail).book.progress;
      };
      await expect
        .poll(async () => (await progress())?.position_ms)
        .toBeGreaterThan((at + 0.25) * 1000);
      const { position_ms, finished } = (await progress())!;
      expect(position_ms).toBeLessThan(24_000);
      expect(finished).toBe(false);
      await checkA11y(page);
    } finally {
      // The page first: an app left open reconnects to the closed port and logs errors.
      await page.close();
      await proxy.close();
    }
  });
}
