import { newUser, password, saveQueue } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { trackId } from './library';

test.use({ expectedErrors: [/status of 404/] });

type Held = Window & { holdTracks?: boolean; releaseTracks?: () => void };

for (const action of ['Play next', 'Add to queue', 'Add to queue: 2020 – Blu']) {
  test(`${action} drops a late answer after switching accounts`, async ({ page }) => {
    const next = await newUser(page, 'queue-next');
    const id = await trackId(page, 'Lungo');
    await saveQueue(page, [id]);
    await newUser(page, 'queue-first', 'admin');
    const folder = action.includes('Blu');
    // Hold the parsed answer, past the point at which aborting fetch alone would stop it.
    await page.addInitScript((folder) => {
      const request = window.fetch;
      const state = window as Held;
      window.fetch = async (input, init) => {
        const response = await request(input, init);
        const url = new URL(input instanceof Request ? input.url : String(input), location.href);
        const match = folder
          ? url.pathname === '/api/tracks' && url.searchParams.has('folder')
          : /^\/api\/albums\/\d+$/.test(url.pathname);
        if (!match || !state.holdTracks) return response;
        state.holdTracks = false;
        const data = await response.json();
        await new Promise<void>((done) => (state.releaseTracks = done));
        return Response.json(data);
      };
    }, folder);
    await page.goto(folder ? '/settings/library/music/Pittori/2020 – Blu' : '/albums');
    const main = page.getByRole('main');
    const button = main
      .getByRole('button', { name: folder ? action : /^Play /, exact: true })
      .first();
    await expect(button).toBeVisible();

    await page.evaluate(() => ((window as Held).holdTracks = true));
    if (folder) await button.click();
    else {
      await button.click({ button: 'right' });
      await page.getByRole('menuitem', { name: action }).click();
    }
    await expect.poll(() => page.evaluate(() => !!(window as Held).releaseTracks)).toBe(true);

    const nav = page.getByRole('navigation', { name: 'Main navigation' });
    await nav.getByRole('button', { name: /Administrator/ }).click();
    await page.getByRole('menuitem', { name: 'Sign out' }).click();
    await page.getByLabel('Username').fill(next);
    await page.getByLabel('Password', { exact: true }).fill(password);
    await page.getByRole('button', { name: 'Sign in', exact: true }).click();
    await page.getByRole('button', { name: /^Open the player: Lungo/ }).click();
    const panel = page.getByRole('region', { name: 'Player', exact: true });
    await expect(panel).toBeVisible();
    await page.evaluate(() => {
      (window as Held).releaseTracks!();
      return new Promise<void>((done) =>
        requestAnimationFrame(() => requestAnimationFrame(() => done()))
      );
    });
    await expect(page.getByText(/^(Playing next|Added to the queue):/)).toHaveCount(0, {
      timeout: 1000
    });
    await expect(panel.getByRole('listitem')).toHaveCount(0);
    expect(
      (await (await page.request.get('/api/me/queue')).json()).tracks.map(
        (t: { id: number }) => t.id
      )
    ).toEqual([id]);
    await checkA11y(page);
  });
}
