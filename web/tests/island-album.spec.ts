import { listener, saveQueue, titles } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { albumId } from './library';

// The synthetic album "Player" has no cover. Its placeholder is still a link.
test.use({ expectedErrors: [/status of 404/] });

for (const phone of [false, true]) {
  test.describe(phone ? 'phone' : 'desktop', () => {
    test.use({
      hasTouch: phone,
      viewport: { width: phone ? 390 : 1440, height: 840 },
      locale: phone ? 'it-IT' : 'en-US'
    });

    test('open the playing album from its artwork without restarting the queue', async ({
      page,
      browserName
    }) => {
      const ids = await listener(page, `art-${browserName}`, browserName);
      await saveQueue(page, ids);
      const id = await albumId(page, 'Player');
      await page.goto('/albums');
      const top = page.getByRole('banner');
      const open = top.getByRole('button', { name: /player: Lungo$/ });
      await top.getByRole('button', { name: phone ? 'Riproduci' : 'Play', exact: true }).click();
      await open.click();
      const panel = page.locator('#player-panel');
      const art = panel.getByRole('link', { name: phone ? 'Vai all’album' : 'Go to album' });
      await expect(art).toHaveAttribute('href', `/albums/${id}`);
      await expect(panel.getByRole('link', { name: 'Player', exact: true })).toHaveAttribute(
        'href',
        `/albums/${id}`
      );
      await checkA11y(page);
      if (phone) await art.tap();
      else await art.click({ position: { x: 125, y: 55 } }); // the exposed edge of the record
      await expect(page).toHaveURL(new RegExp(`/albums/${id}$`));
      await expect(panel).toHaveCount(0);
      await expect(open).toBeVisible();
      await expect(
        top.getByRole('button', { name: phone ? 'Pausa' : 'Pause', exact: true })
      ).toBeVisible();

      await page.goBack();
      await open.click();
      await expect(panel.locator('.up-next .name')).toHaveText(titles.slice(1));
      await art.press('Enter');
      await expect(page).toHaveURL(new RegExp(`/albums/${id}$`));
      await expect(panel).toHaveCount(0);
    });
  });
}

test('artwork without an album id has no destination', async ({ page, browserName }) => {
  await saveQueue(page, await listener(page, `no-album-${browserName}`, browserName));
  await page.route('**/api/me/queue', async (route) => {
    if (route.request().method() !== 'GET') return route.continue();
    const response = await route.fetch();
    const queue = await response.json();
    delete queue.tracks[0].album_id;
    await route.fulfill({ response, json: queue });
  });
  await page.goto('/albums');
  await page.getByRole('button', { name: /player: Lungo$/ }).click();
  const panel = page.locator('#player-panel');
  await expect(panel.locator('.art')).toBeVisible();
  await expect(panel.locator('a[href*="/albums/"]')).toHaveCount(0);
  await panel.locator('.art').click();
  await expect(panel).toBeVisible();
  await expect(page).toHaveURL(/\/albums$/);
});
