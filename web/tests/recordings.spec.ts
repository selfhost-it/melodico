import { checkA11y, expect, signIn, test } from './fixtures';
import { issue, list } from './issues';

test.use({ expectedErrors: [/status of 409/] });

const url = '/settings/library#sync-problems';
const endpoint = '**/api/admin/library/albums/2/recordings';
function row(id: number, title: string, guest: string) {
  const saved = {
    title,
    artist: 'Paper Coast',
    album: 'Blue Harbour',
    path: id + ' ' + title + '.mp3',
    duration_ms: 201000,
    number: id,
    disc: 1,
    release_id: null,
    recording_id: null
  };
  return {
    track_id: id,
    saved,
    current: { ...saved, artist: 'Paper Coast, ' + guest },
    can_confirm: true,
    reasons: ['artist'],
    group: 'guests'
  };
}
const first = row(1, 'Little Boats', 'Sky');
const second = row(2, 'Long Way Home', 'Kai');
const third = row(3, 'Seaside', 'Pia');
const blocked = {
  ...third,
  group: null,
  can_confirm: false,
  reasons: ['recording_id'],
  saved: { ...third.saved, recording_id: 'original' },
  current: { ...third.saved, recording_id: 'replacement' }
};

test('a group permits exclusions, a conflicting ID stays separate and a stale choice is never replayed', async ({
  page
}) => {
  await signIn(page);
  const item = { ...issue(2, 'ambiguous', 'Blue Harbour'), tracks: 3 };
  await list(page, [item]);
  const saves: unknown[] = [];
  await page.route(endpoint, async (route) => {
    if (route.request().method() === 'GET')
      return route.fulfill({
        json: {
          revision: String(saves.length),
          destination: 'data',
          rows: [first, second, blocked]
        }
      });
    saves.push(route.request().postDataJSON());
    if (saves.length === 1)
      return route.fulfill({
        status: 409,
        json: { error: { code: 'comparison_changed', message: 'Changed' } }
      });
    item.tracks = 1;
    return route.fulfill({ status: 204 });
  });
  await page.goto(url);
  const open = page.getByRole('button', { name: /Review tracks.*Blue Harbour/ });
  await open.press('Enter');
  const dialog = page.getByRole('dialog');
  const save = dialog.getByRole('button', { name: 'Apply to the catalog' });
  const mark = dialog.getByRole('button', { name: 'Mark group as matching' });
  await expect(save).toBeDisabled();
  await expect(dialog.getByRole('radio', { name: 'Same recording' }).last()).toBeDisabled();
  await mark.click();
  await expect(dialog.getByRole('radio', { name: 'Same recording', checked: true })).toHaveCount(2);
  await dialog.getByRole('radio', { name: 'Decide later' }).nth(1).check();
  await checkA11y(page);
  await save.click();
  await expect(dialog.getByRole('alert')).toContainText('changed');
  await dialog.getByRole('button', { name: 'Reload comparison' }).click();
  await expect(mark).toBeVisible();
  await expect(save).toBeDisabled();
  await dialog.getByRole('radio', { name: 'Same recording' }).first().check();
  await dialog.getByRole('radio', { name: 'Different recording' }).last().check();
  await save.click();
  await expect(dialog).toHaveCount(0);
  await expect(page.getByText('1 track to review')).toBeVisible();
  expect(saves).toEqual([
    { revision: '0', decisions: [{ track_id: 1, same: true }] },
    {
      revision: '1',
      decisions: [
        { track_id: 1, same: true },
        { track_id: 3, same: false }
      ]
    }
  ]);
});

test.describe('phone in Italian', () => {
  test.use({ viewport: { width: 390, height: 844 }, locale: 'it-IT' });
  test('review is readable and cancellation makes no changes', async ({ page }) => {
    await signIn(page);
    await list(page, [{ ...issue(2, 'ambiguous', 'Blue Harbour'), tracks: 1 }]);
    let writes = 0;
    await page.route(endpoint, async (route) => {
      if (route.request().method() !== 'GET') writes++;
      await route.fulfill({ json: { revision: '0', destination: 'album', rows: [first] } });
    });
    await page.goto(url);
    const open = page.getByRole('button', { name: /Verifica brani.*Blue Harbour/ });
    await open.click();
    const dialog = page.getByRole('dialog');
    await expect(dialog.getByText('Paper Coast, Sky', { exact: true })).toBeVisible();
    expect(await dialog.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
    await checkA11y(page);
    await dialog.getByRole('radio', { name: 'Stessa registrazione' }).check();
    await page.keyboard.press('Escape');
    await expect(open).toBeFocused();
    expect(writes).toBe(0);
  });
});

test('a pending folder write keeps decisions visible without submitting twice', async ({
  page
}) => {
  await signIn(page);
  await list(page, [{ ...issue(2, 'ambiguous', 'Blue Harbour'), tracks: 1 }]);
  let writes = 0;
  await page.route(endpoint, async (route) => {
    if (route.request().method() === 'GET')
      return route.fulfill({ json: { revision: '0', destination: 'album', rows: [first] } });
    writes++;
    return route.fulfill({ status: 202, body: '' });
  });
  await page.goto(url);
  await page.getByRole('button', { name: /Review tracks.*Blue Harbour/ }).click();
  const dialog = page.getByRole('dialog');
  const same = dialog.getByRole('radio', { name: 'Same recording' });
  await same.check();
  const save = dialog.getByRole('button', { name: 'Save choices' });
  await save.click();
  await expect(dialog.getByRole('alert')).toContainText('saved in the catalog');
  await expect(same).toBeChecked();
  await expect(same).toBeDisabled();
  await expect(save).toBeDisabled();
  await checkA11y(page);
  await page.keyboard.press('Escape');
  await expect(dialog).toHaveCount(0);
  expect(writes).toBe(1);
});
