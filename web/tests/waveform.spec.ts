import { listener, saveQueue } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { trackId } from './library';
import { emit, trackEvents } from './track-events';

test('a panel requests the current waveform on demand and shows flat bars until it arrives', async ({
  page,
  browserName
}) => {
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  const ids = await listener(page, 'wave', browserName, 'listener');
  await saveQueue(page, ids);
  const seen: number[] = [];
  const release = Promise.withResolvers<void>();
  await page.route('**/api/tracks/*/waveform', async (route) => {
    const id = Number(new URL(route.request().url()).pathname.split('/').at(-2));
    seen.push(id);
    await release.promise;
    const bars = Array.from({ length: 56 }, (_, i) => (i === 6 ? 100 : 0));
    await route.fulfill({ json: { bars: id === ids[0] ? bars : null } });
  });
  const panel = page.getByRole('region', { name: 'Player', exact: true });
  const bars = panel.locator('.bars span');
  const heights = () => bars.evaluateAll((els) => els.map((el) => el.clientHeight));
  try {
    await page.goto('/albums');
    const open = page.getByRole('button', { name: 'Open the player: Lungo' });
    await expect(open).toBeVisible();
    expect(seen).toEqual([]);
    await open.click();
    await expect(bars).toHaveCount(56);
    expect(new Set(await heights()).size).toBe(1);
    expect((await heights())[0]).toBeLessThan(8);
    await expect.poll(() => seen).toEqual([ids[0]]);
  } finally {
    release.resolve();
  }
  await expect.poll(async () => (await heights())[6]).toBeGreaterThan(24);
  expect((await heights())[0]).toBeLessThan(8);
  await checkA11y(page);
  await expect(bars.nth(6)).toHaveCSS('transition-property', 'height');
  await panel.getByRole('button', { name: 'Next track' }).click();
  await expect.poll(() => seen).toContain(ids[1]);
  await expect(bars.nth(6)).toHaveCSS('transition-duration', '0s');
  expect(new Set(await heights())).toEqual(new Set([4]));
});

test('playback advances the bars, clock and slider without a drag', async ({
  page,
  browserName
}) => {
  await saveQueue(page, await listener(page, 'wave-play', browserName));
  await page.goto('/albums');
  await page.getByRole('button', { name: 'Open the player: Lungo' }).click();
  const panel = page.getByRole('region', { name: 'Player', exact: true });
  const slider = panel.getByRole('slider', { name: 'Progress' });
  const position = async () => Number(await slider.getAttribute('aria-valuenow'));
  const played = () => panel.locator('.bars .played').count();
  const clock = panel.locator('.time > span').first();
  await panel.getByRole('button', { name: 'Play', exact: true }).click();
  await expect.poll(played).toBeGreaterThan(2);
  expect(await position()).toBeGreaterThan(1);
  await expect(clock).not.toHaveText('0:00');

  await slider.press('ArrowRight');
  const afterSeek = await position();
  const bars = await played();
  const time = await clock.innerText();
  await expect.poll(position).toBeGreaterThan(afterSeek + 1);
  expect(await played()).toBeGreaterThan(bars);
  await expect(clock).not.toHaveText(time);
  await checkA11y(page);
});

test('with no waveform the slider follows a drag and still works at 320px', async ({
  page,
  browserName
}) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.setViewportSize({ width: 320, height: 800 });
  await saveQueue(page, await listener(page, 'wave-drag', browserName));
  await page.route('**/api/tracks/*/waveform', (route) => route.fulfill({ json: { bars: null } }));
  await page.goto('/albums');
  await page.getByRole('button', { name: 'Open the player: Lungo' }).click();
  const panel = page.getByRole('region', { name: 'Player', exact: true });
  const slider = panel.getByRole('slider', { name: 'Progress' });
  const bars = panel.locator('.bars');
  const spans = bars.locator('span');
  await expect(spans).toHaveCount(56);
  await expect(spans.last()).toBeInViewport({ ratio: 0.95 });
  expect(await bars.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
  const widths = await spans.evaluateAll((els) => els.map((el) => el.clientWidth));
  expect(Math.min(...widths)).toBeGreaterThanOrEqual(1);
  const box = (await bars.boundingBox())!;
  const move = (fraction: number) =>
    page.mouse.move(box.x + fraction * box.width, box.y + box.height / 2);
  await move(0.25);
  await page.mouse.down();
  const elapsed = panel.locator('.time > span').first();
  const played = () => bars.locator('.played').count();
  await expect.poll(played).toBeGreaterThan(10);
  expect(await played()).toBeLessThan(18);
  await expect(elapsed).toHaveText(/0:1[2-8]/);
  await move(0.75);
  await expect.poll(played).toBeGreaterThan(38);
  await expect(elapsed).toHaveText(/0:4[2-8]/);
  await page.mouse.up();
  await slider.press('Home');
  await expect(slider).toHaveAttribute('aria-valuetext', '0:00 of 1:00');
  await slider.press('ArrowRight');
  await expect(slider).toHaveAttribute('aria-valuetext', '0:01 of 1:00');

  await move(0.75);
  await page.mouse.down();
  await expect.poll(played).toBeGreaterThan(38);
  await slider.dispatchEvent('pointercancel');
  await expect(elapsed).toHaveText('0:01');
  await expect(slider).toBeFocused();
  await move(0.25);
  await page.mouse.up();
  await expect(slider).toHaveAttribute('aria-valuetext', '0:01 of 1:00');
  await expect.poll(played).toBe(1);
  await checkA11y(page);
});

test('an arrow key during a drag keeps the pointer preview active until release', async ({
  page,
  browserName
}) => {
  await saveQueue(page, await listener(page, 'wave-key', browserName));
  await page.goto('/albums');
  await page.getByRole('button', { name: 'Open the player: Lungo' }).click();
  const panel = page.getByRole('region', { name: 'Player', exact: true });
  const slider = panel.getByRole('slider', { name: 'Progress' });
  const elapsed = panel.locator('.time > span').first();
  const box = (await panel.locator('.bars').boundingBox())!;
  const move = (fraction: number) =>
    page.mouse.move(box.x + fraction * box.width, box.y + box.height / 2);
  await move(0.25);
  await page.mouse.down();
  const start = Number(await slider.getAttribute('aria-valuenow'));
  await page.keyboard.press('ArrowRight');
  await expect(slider).toHaveAttribute('aria-valuenow', String(start + 1));
  await move(0.75);
  await expect(elapsed).toHaveText(/0:4[2-8]/);
  expect(await panel.locator('.bars .played').count()).toBeGreaterThan(38);
  await page.mouse.up();
  await panel.getByRole('button', { name: 'Collapse the player' }).click();
  await expect(panel).toHaveCount(0);
  await page.getByRole('button', { name: 'Open the player: Lungo' }).click();
  await expect(slider).toHaveAttribute('aria-valuetext', /0:4[2-8] of 1:00/);
  await checkA11y(page);
});

test('a drag cannot seek the next track after an automatic transition', async ({
  page,
  browserName
}) => {
  const [long] = await listener(page, 'wave-next', browserName);
  await saveQueue(page, [await trackId(page, 'Prima', 'Senza pause'), long]);
  await page.goto('/albums');
  await page.getByRole('button', { name: 'Open the player: Prima' }).click();
  const panel = page.getByRole('region', { name: 'Player', exact: true });
  const slider = panel.getByRole('slider', { name: 'Progress' });
  await panel.getByRole('button', { name: 'Play', exact: true }).click();
  const box = (await panel.locator('.bars').boundingBox())!;
  const move = (fraction: number) =>
    page.mouse.move(box.x + fraction * box.width, box.y + box.height / 2);
  await move(0.5);
  await page.mouse.down();
  await expect(slider).toHaveAttribute('aria-valuenow', '4');
  await expect(panel.locator('.title')).toHaveText('Lungo', { timeout: 30_000 });
  await expect(slider).toBeFocused();
  await move(0.75);
  await page.mouse.up();
  expect(Number(await slider.getAttribute('aria-valuenow'))).toBeLessThan(20);
  expect(await panel.locator('.bars .played').count()).toBeLessThan(20);
  await checkA11y(page);
});

test('the panel shows measured levels from the original audio', async ({ page, browserName }) => {
  const ids = await listener(page, 'wave-audio', browserName, 'listener');
  await saveQueue(page, ids);
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.goto('/albums');
  const read = page.waitForResponse('**/api/tracks/' + ids[0] + '/waveform');
  await page.getByRole('button', { name: 'Open the player: Lungo' }).click();
  const response = await read;
  expect(response.status()).toBe(200);
  const { bars } = (await response.json()) as { bars: number[] };
  expect(bars).toHaveLength(56);
  expect(Math.max(...bars)).toBe(100);
  const rendered = page.getByRole('region', { name: 'Player', exact: true }).locator('.bars span');
  await expect
    .poll(() =>
      rendered.evaluateAll((els) =>
        els.map((el) => Math.round(parseFloat(getComputedStyle(el).height)))
      )
    )
    .toEqual(bars.map((value) => Math.round(4 + 0.26 * value)));
  await checkA11y(page);
});

for (const state of ['pending', 'visible']) {
  test(`a scan replaces a ${state} waveform without reopening the panel`, async ({
    page,
    browserName
  }) => {
    await saveQueue(page, await listener(page, 'wave-scan', browserName));
    await page.emulateMedia({ reducedMotion: 'no-preference' });
    await trackEvents(page);
    const old = Promise.withResolvers<void>();
    const fresh = Promise.withResolvers<void>();
    let reads = 0;
    await page.route('**/api/tracks/*/waveform', async (route) => {
      const first = ++reads === 1;
      await (first ? old : fresh).promise;
      // The server discards a result whose fingerprint changed during calculation.
      const peak = first ? 6 : 42;
      const bars =
        first && state === 'pending'
          ? null
          : Array.from({ length: 56 }, (_, i) => (i === peak ? 100 : 0));
      await route.fulfill({ json: { bars } });
    });
    const bars = page.locator('#player-panel .bars span');
    try {
      await page.goto('/albums');
      await page.getByRole('button', { name: 'Open the player: Lungo' }).click();
      await expect.poll(() => reads).toBe(1);
      if (state === 'visible') {
        old.resolve();
        await expect(bars.nth(6)).toHaveCSS('height', '30px');
      }
      await emit(page, { name: 'job.finished', data: { kind: 'scan', id: 2, state: 'done' } });
      await expect.poll(() => reads).toBe(2);
      await expect(bars.nth(6)).toHaveCSS('transition-duration', '0s');
      await expect(bars.nth(6)).toHaveCSS('height', '4px');
      await expect(bars.nth(42)).toHaveCSS('height', '4px');
      fresh.resolve();
      await expect(bars.nth(42)).toHaveCSS('height', '30px');
    } finally {
      old.resolve();
      fresh.resolve();
      await page.unrouteAll({ behavior: 'wait' });
    }
    await expect(bars.nth(6)).toHaveCSS('height', '4px');
    await expect(bars.nth(42)).toHaveCSS('height', '30px');
    await checkA11y(page);
  });
}
