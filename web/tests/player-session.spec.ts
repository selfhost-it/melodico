import { devURL } from './dev';
import { checkA11y, expect } from './fixtures';
import { test, openPlayer } from './music-player';

test.use({ baseURL: devURL });

type MediaProbe = {
  elements: HTMLAudioElement[];
  position?: number;
  handlers: Map<MediaSessionAction, MediaSessionActionHandler>;
};

declare global {
  interface Window {
    musicProbe: MediaProbe;
  }
}

test('a playing media element and the system controls follow decoded music', async ({
  page,
  browserName
}) => {
  await page.addInitScript(() => {
    const probe: MediaProbe = { elements: [], handlers: new Map() };
    window.musicProbe = probe;
    const Original = window.Audio;
    window.Audio = function (src?: string) {
      const audio = new Original(src);
      probe.elements.push(audio);
      return audio;
    } as unknown as typeof Audio;
    const session = navigator.mediaSession;
    if (!session) return;
    const handle = session.setActionHandler.bind(session);
    session.setActionHandler = (action, handler) => {
      handle(action, handler);
      if (handler) probe.handlers.set(action, handler);
      else probe.handlers.delete(action);
    };
    const position = session.setPositionState?.bind(session);
    if (position)
      session.setPositionState = (state) => {
        position(state);
        probe.position = state?.position;
      };
  });

  const [first, second] = await openPlayer(page, ['Prima', 'Seconda'], 'gapless=1&session');
  await expect(page.getByTestId('mode')).toHaveText('buffer', { timeout: 6000 });
  const active = () =>
    page.evaluate(() =>
      window.musicProbe.elements.some(
        (a) =>
          !a.paused &&
          !a.muted &&
          a.volume > 0 &&
          a.readyState >= 2 &&
          a.loop &&
          a.currentSrc.startsWith('blob:')
      )
    );
  await expect.poll(active).toBe(true);
  const supported = await page.evaluate(
    () => 'mediaSession' in navigator && 'MediaMetadata' in window
  );
  if (browserName === 'chromium') expect(supported).toBe(true);
  if (supported) {
    const command = (action: MediaSessionAction) =>
      page.evaluate((name) => {
        const handler = window.musicProbe.handlers.get(name);
        if (!handler) throw new Error('Missing media action ' + name);
        handler({ action: name });
      }, action);
    const media = () =>
      page.evaluate(() => [
        navigator.mediaSession.metadata?.title,
        navigator.mediaSession.playbackState
      ]);
    await expect.poll(media).toEqual(['Prima', 'playing']);
    if (await page.evaluate(() => !!navigator.mediaSession.setPositionState)) {
      await expect.poll(() => page.evaluate(() => window.musicProbe.position)).toBeGreaterThan(0);
    }
    await command('pause');
    await expect(page.getByTestId('state')).toHaveText('paused');
    await expect.poll(media).toEqual(['Prima', 'paused']);
    await expect.poll(active).toBe(false);
    await command('play');
    await expect(page.getByTestId('mode')).toHaveText('buffer');
    await expect.poll(active).toBe(true);
    await expect.poll(media).toEqual(['Prima', 'playing']);
    await command('nexttrack');
    await expect(page.getByTestId('track')).toHaveText(String(second));
    await expect.poll(media).toEqual(['Seconda', 'playing']);
    await expect.poll(active).toBe(true);
    await command('previoustrack');
    await expect(page.getByTestId('track')).toHaveText(String(first));
    await expect.poll(media).toEqual(['Prima', 'playing']);
  }
  await checkA11y(page);
});
