import type { Page } from '@playwright/test';
import { listener, saveQueue } from './accounts';
import { checkA11y, expect, test } from './fixtures';

// The player island in the top bar of every page, against the test server (tests/server.sh):
// compact and full, paused and playing, from the keyboard, with axe in each state. Each test has a user
// of its own, so the browsers that run in parallel do not share a queue.
test.use({ locale: 'it-IT' });

const opener = (page: Page, title = 'Lungo') =>
  page.getByRole('button', { name: `Apri il player: ${title}` });
const panel = (page: Page) => page.getByRole('region', { name: 'Player' });

test('the island hides with an empty queue; compact, it plays and pauses', async ({
  page,
  browserName
}) => {
  const ids = await listener(page, `island-${browserName}`, browserName);
  await page.goto('/albums');
  await expect(page.getByRole('heading', { level: 1, name: 'Album' })).toBeVisible();
  await expect(page.getByRole('button', { name: /^Apri il player/ })).toHaveCount(0);
  await checkA11y(page);

  await saveQueue(page, ids);
  await page.reload();
  await expect(opener(page)).toHaveAttribute('aria-expanded', 'false');
  const top = page.getByRole('banner');
  const record = top.locator('.vinyl');
  await expect(record).toHaveCSS('animation-play-state', 'paused');
  await checkA11y(page);

  await top.getByRole('button', { name: 'Riproduci', exact: true }).click();
  await expect(top.getByRole('button', { name: 'Pausa', exact: true })).toBeVisible();
  await expect(record).toHaveCSS('animation-play-state', 'running');
  await checkA11y(page);
  // "Riduci movimento": the record stands still.
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await expect(record).toHaveCSS('animation-name', 'none');
  await top.getByRole('button', { name: 'Pausa', exact: true }).click();
  await expect(top.getByRole('button', { name: 'Riproduci', exact: true })).toBeVisible();
});

test('the full player works from the keyboard', async ({ page, browserName }) => {
  await saveQueue(page, await listener(page, `island-${browserName}`, browserName));
  await page.goto('/albums');
  await opener(page).focus();
  await page.keyboard.press('Enter');
  const full = panel(page);
  await expect(full).toBeVisible();
  await expect(full.getByRole('button', { name: 'Riduci il player' })).toBeFocused();
  await expect(full.getByText('In pausa')).toBeVisible();
  await checkA11y(page);

  const press = async (name: string | RegExp) => {
    await full.getByRole('button', { name, exact: true }).focus();
    await page.keyboard.press('Enter');
  };
  await press('Riproduci');
  await expect(full.getByRole('button', { name: 'Pausa', exact: true })).toBeVisible();
  await expect(full.getByText('In riproduzione')).toBeVisible();
  await checkA11y(page);
  await press('Pausa');
  await expect(full.getByText('In pausa')).toBeVisible();

  // The progress tells the time; the arrows seek.
  const progress = full.getByRole('slider', { name: 'Avanzamento' });
  await expect(progress).toHaveAttribute('aria-valuetext', /^0:0\d di 1:00$/);
  // The track played for a few seconds before the pause: the arrows count from where it stopped.
  const end = Number(await progress.getAttribute('aria-valuenow')) + 12;
  await progress.focus();
  for (let i = 0; i < 12; i++) await page.keyboard.press('ArrowRight');
  await expect(progress).toHaveAttribute('aria-valuenow', String(end));
  await expect(progress).toHaveAttribute('aria-valuetext', `0:${end} di 1:00`);
  // The 56 bars of the progress, in the accent up to the position.
  await expect(full.locator('.bars span')).toHaveCount(56);
  await expect(full.locator('.bars .played')).toHaveCount(Math.ceil((56 * end) / 60));

  const volume = full.getByRole('slider', { name: 'Volume' });
  await expect(volume).toHaveAttribute('aria-valuetext', '100%');
  await volume.focus();
  await page.keyboard.press('ArrowLeft');
  await expect(volume).toHaveAttribute('aria-valuetext', '95%');

  for (const name of ['Muto', 'Riproduzione casuale']) {
    const toggle = full.getByRole('button', { name, exact: true });
    await expect(toggle).toHaveAttribute('aria-pressed', 'false');
    await press(name);
    await expect(toggle).toHaveAttribute('aria-pressed', 'true');
  }
  // Repeat: off, the queue, the track, off.
  await press('Ripeti');
  await expect(full.getByRole('button', { name: 'Ripeti', exact: true })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  await press('Ripeti');
  await expect(full.getByRole('button', { name: 'Ripeti il brano' })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  await press('Ripeti il brano');
  await expect(full.getByRole('button', { name: 'Ripeti', exact: true })).toHaveAttribute(
    'aria-pressed',
    'false'
  );
  await press('Riproduzione casuale');

  // Next: Lungo does not come back, the queue stops on its last track.
  await press('Brano successivo');
  await expect(opener(page)).toHaveCount(0);
  await page.keyboard.press('Escape');
  await expect(full).toBeHidden();
  await expect(page.getByRole('button', { name: /^Apri il player/ })).toBeFocused();
});

test('"Prossimi" moves and removes the next tracks', async ({ page, browserName }) => {
  await saveQueue(page, await listener(page, `island-${browserName}`, browserName));
  await page.goto('/albums');
  await opener(page).click();
  const rows = panel(page).getByRole('listitem');
  await expect(rows).toHaveCount(2);
  await expect(rows.nth(0)).toContainText('Blu');
  await expect(panel(page).getByRole('button', { name: 'Sposta su: Blu' })).toBeDisabled();
  await checkA11y(page);

  await panel(page).getByRole('button', { name: 'Sposta giù: Blu' }).click();
  await expect(rows.nth(0)).toContainText('traccia_03_finale(1)');
  await expect(rows.nth(1)).toContainText('Blu');

  await panel(page).getByRole('button', { name: 'Rimuovi dalla coda: Blu' }).focus();
  await page.keyboard.press('Enter');
  await expect(rows).toHaveCount(1);
  await expect(
    panel(page).getByRole('button', { name: 'Rimuovi dalla coda: traccia_03_finale(1)' })
  ).toBeFocused();
  // The change reaches the server.
  await expect
    .poll(
      async () =>
        ((await (await page.request.get('/api/me/queue')).json()) as { tracks: unknown[] }).tracks
          .length,
      { timeout: 10_000 }
    )
    .toBe(2);
});

test('"Prossimi" moves a track past the disabled ones it hides', async ({ page, browserName }) => {
  const [lungo, blu, finale] = await listener(page, `island-${browserName}`, browserName);
  const disabled = await page.request.put(`/api/disabled-tracks/${blu}`, {
    headers: { 'sec-fetch-site': 'same-origin' }
  });
  expect(disabled.ok()).toBe(true);
  await saveQueue(page, [lungo, finale, blu, lungo]);
  await page.goto('/albums');
  await opener(page).click();
  const rows = panel(page).getByRole('listitem');
  await expect(rows).toHaveCount(2);
  await expect(rows.nth(0)).toContainText('traccia_03_finale(1)');

  await panel(page).getByRole('button', { name: 'Sposta giù: traccia_03_finale(1)' }).click();
  await expect(rows.nth(0)).toContainText('Lungo');
  await expect(rows.nth(1)).toContainText('traccia_03_finale(1)');
  await expect(
    panel(page).getByRole('button', { name: 'Sposta giù: traccia_03_finale(1)' })
  ).toBeDisabled();

  await panel(page).getByRole('button', { name: 'Sposta su: traccia_03_finale(1)' }).click();
  await expect(rows.nth(0)).toContainText('traccia_03_finale(1)');
});
