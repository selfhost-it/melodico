import type { Page } from '@playwright/test';
import { mute, newUser } from './accounts';
import { checkA11y, expect, test } from './fixtures';

// The selection of the Tracks page against the test server (tests/server.sh),
// with a user of its own in each test: disabled tracks are per user.
// The albums of the edge library have no cover: GET /api/images/album/{id} answers 404.
test.use({ expectedErrors: [/status of 404/] });

async function open(page: Page, browserName: string, prefix: string) {
  await newUser(page, `tracks-select-${prefix}-${browserName}`);
  await mute(page, browserName === 'firefox');
  await page.goto('/tracks');
  const table = page.getByRole('table', { name: 'Tracks' });
  await expect(table.getByRole('row').nth(1)).toBeVisible();
  const row = (i: number) => table.getByRole('row').nth(i + 1);
  return {
    table,
    row,
    box: (i: number) => row(i).getByRole('checkbox'),
    // The plays cell: no link or button in it.
    plays: (i: number) => row(i).getByRole('cell').nth(5),
    bar: page.getByRole('group', { name: 'Actions on the selected tracks' })
  };
}

test('a click, Ctrl/⌘+click and Shift+click select tracks', async ({ page, browserName }) => {
  const { table, box, plays, bar } = await open(page, browserName, 'mouse');
  await plays(0).click();
  await expect(box(0)).toHaveAttribute('aria-checked', 'true');
  await expect(bar).toContainText('1 track ·');
  // The bar takes the place of the filters.
  await expect(page.getByRole('group', { name: 'Filter by status' })).toHaveCount(0);
  await plays(2).click({ modifiers: ['ControlOrMeta'] });
  await expect(bar).toContainText('2 tracks ·');
  // Shift: the rows from the last one clicked, instead of the selection.
  await plays(4).click({ modifiers: ['Shift'] });
  await expect(bar).toContainText('3 tracks ·');
  for (const [i, on] of [false, false, true, true, true].entries()) {
    await expect(box(i)).toHaveAttribute('aria-checked', String(on));
  }
  await checkA11y(page);
  // The header checkbox: every track shown, then none.
  const rows = Number(await table.getAttribute('aria-rowcount')) - 1;
  await table.getByRole('checkbox', { name: `Select the ${rows} tracks shown` }).click();
  await expect(bar).toContainText(`${rows} tracks ·`);
  await table.getByRole('checkbox', { name: 'Deselect the tracks shown' }).click();
  await expect(bar).toHaveCount(0);
  await expect(page.getByRole('group', { name: 'Filter by status' })).toBeVisible();
});

test('Space and Shift+arrows select tracks, and the bar disables them', async ({
  page,
  browserName
}) => {
  const { row, box, bar } = await open(page, browserName, 'keys');
  await box(0).focus();
  await page.keyboard.press('Space');
  await expect(box(0)).toHaveAttribute('aria-checked', 'true');
  await page.keyboard.press('Shift+ArrowDown');
  await page.keyboard.press('Shift+ArrowDown');
  await expect(box(2)).toBeFocused();
  await expect(bar).toContainText('3 tracks ·');
  await page.keyboard.press('Shift+ArrowUp');
  await expect(box(1)).toBeFocused();
  await expect(box(2)).toHaveAttribute('aria-checked', 'false');
  await expect(bar).toContainText('2 tracks ·');
  await bar.getByRole('button', { name: 'Disable' }).click();
  await expect(page.getByText('2 tracks disabled')).toBeVisible();
  await expect(bar).toHaveCount(0);
  for (const i of [0, 1]) await expect(row(i).getByText('Disabled', { exact: true })).toBeVisible();
  const status = page.getByRole('group', { name: 'Filter by status' });
  await expect(status.getByRole('button', { name: /^Disabled/ })).toContainText('2');
});

test('the bar clears the selection', async ({ page, browserName }) => {
  const { box, bar } = await open(page, browserName, 'clear');
  await box(1).click();
  await expect(bar).toContainText('1 track ·');
  await bar.getByRole('button', { name: 'Clear the selection' }).click();
  await expect(bar).toHaveCount(0);
  await expect(box(1)).toHaveAttribute('aria-checked', 'false');
});

test('the bar puts the selected tracks in a new playlist, then in that one', async ({
  page,
  browserName
}) => {
  const { box, bar } = await open(page, browserName, 'playlist');
  await box(0).click();
  await box(1).click();
  await bar.getByRole('button', { name: 'Add to playlist' }).click();
  const create = page.getByRole('menuitem', { name: /^New playlist with these tracks/ });
  await expect(create).toContainText('2 tracks · ');
  await checkA11y(page);
  await create.click();
  const dialog = page.getByRole('dialog', { name: 'New playlist' });
  await dialog.getByRole('textbox', { name: 'Name' }).fill('Dalla selezione');
  await dialog.getByRole('button', { name: 'Create playlist' }).click();
  await expect(
    page.getByText('Created the playlist “Dalla selezione” with 2 tracks')
  ).toBeVisible();
  await expect(bar).toHaveCount(0);

  await box(2).click();
  await bar.getByRole('button', { name: 'Add to playlist' }).click();
  await page.getByRole('menuitem', { name: /^Dalla selezione/ }).click();
  await expect(page.getByText('1 track added to Dalla selezione')).toBeVisible();
  await expect(bar).toHaveCount(0);
  const lists = await page.request.get('/api/playlists');
  const made = ((await lists.json()) as { name: string; track_count: number }[]).find(
    (p) => p.name === 'Dalla selezione'
  );
  expect(made?.track_count).toBe(3);
});
