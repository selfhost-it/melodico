import type { AudiobookDetail } from '../src/lib/audiobooks/types';
import { mute } from './accounts';
import { bookView, lighthouse } from './audiobook-fixtures';
import { checkA11y, expect, test } from './fixtures';

test.use(bookView);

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
