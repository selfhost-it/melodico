import type { Page } from '@playwright/test';
import { checkA11y, expect, signIn, test } from './fixtures';

test.use({ locale: 'it-IT', viewport: { width: 1440, height: 900 } });

const path = '/authors/1';
const dialog = (page: Page) => page.getByRole('dialog', { name: 'Modifica l’autore' });
const heading = (page: Page) => page.getByRole('heading', { level: 1 });
const menu = (page: Page) =>
  page
    .getByRole('region', { name: 'Autore', exact: true })
    .getByRole('button', { name: /Altre azioni/ });
const nameField = (page: Page) => dialog(page).getByRole('textbox', { name: 'Nome', exact: true });
async function open(page: Page) {
  await menu(page).click();
  await page.getByRole('menuitem', { name: /Modifica l’autore/ }).click();
  await expect(nameField(page)).toBeFocused();
}

async function save(page: Page) {
  await dialog(page).getByRole('button', { name: 'Salva' }).click();
}

// Names and images apply to every account. Keep each browser's edits private to this page.
async function editable(page: Page, portrait?: Buffer) {
  await signIn(page);
  const author = { id: 1, tag_name: 'Ada North', name: 'Ada North', sort_name: '', image: '' };
  const changes: unknown[] = [];
  await page.route('**/api/audiobooks/authors', (route) =>
    route.fulfill({ json: { items: [author] } })
  );
  await page.route('**/api/audiobooks/authors/1', (route) => {
    if (route.request().method() === 'PATCH') {
      const patch = route.request().postDataJSON();
      changes.push(patch);
      Object.assign(author, patch);
      author.name ||= author.tag_name;
    }
    return route.fulfill({ json: author });
  });
  await page.route('**/api/audiobooks/authors/1/image*', (route) => {
    const request = route.request();
    // WebKit can omit a File body from intercepted requests. Serve the selected PNG directly.
    if (request.method() === 'GET')
      return route.fulfill({ contentType: 'image/png', body: portrait });
    if (request.method() === 'PUT') {
      expect(request.headers()['content-type']).toBe('image/png');
      author.image = 'uploaded';
    } else {
      expect(request.method()).toBe('DELETE');
      author.image = '';
    }
    return route.fulfill({ status: 204 });
  });
  await page.goto(path);
  return changes;
}

test('edit and clear names, with keyboard focus returning to the menu', async ({ page }) => {
  const changes = await editable(page);
  await open(page);
  const form = dialog(page);
  const sort = form.getByRole('textbox', { name: 'Nome per l’ordine' });
  await expect(nameField(page)).toHaveAttribute('maxlength', '200');
  await expect(sort).toHaveAttribute('placeholder', 'North, Ada');
  await page.keyboard.press('Shift+Tab');
  await page.keyboard.press('Shift+Tab');
  await expect(form.locator(':focus')).toHaveCount(1);
  await checkA11y(page);
  await page.keyboard.press('Escape');
  await expect(menu(page)).toBeFocused();
  await open(page);
  await nameField(page).fill('A. North');
  await sort.fill('North, A.');
  await save(page);
  await expect(heading(page)).toHaveText('A. North');
  await expect(page).toHaveTitle('A. North – melodico');
  await page.getByRole('link', { name: 'Autori', exact: true }).click();
  await expect(page.getByRole('main').getByText('N', { exact: true }).first()).toBeVisible();
  const search = page.getByRole('searchbox', { name: 'Cerca autori e audiolibri' });
  await search.fill('zzz');
  await expect(page.getByText('Nessun autore per questa ricerca.')).toBeVisible();
  await search.fill('Ada');
  await page.getByRole('link', { name: 'A. North' }).click();
  await open(page);
  await expect(sort).toHaveValue('North, A.');
  await nameField(page).fill('');
  await save(page);
  await expect(heading(page)).toHaveText('Ada North');
  expect(changes).toEqual([{ name: 'A. North', sort_name: 'North, A.' }, { name: '' }]);
});

test('preview, save and remove a photo from the header and the list', async ({ page }) => {
  const buffer = Buffer.from(
    await page.evaluate(() => {
      const canvas = document.createElement('canvas');
      canvas.width = canvas.height = 80;
      const ctx = canvas.getContext('2d')!;
      ctx.fillStyle = '#ff782a';
      ctx.fillRect(0, 0, 80, 80);
      return canvas.toDataURL().split(',')[1];
    }),
    'base64'
  );
  const changes = await editable(page, buffer);
  await open(page);
  const picker = dialog(page).locator('input[type=file]');
  await picker.setInputFiles({ name: 'portrait.png', mimeType: 'image/png', buffer });
  await expect(dialog(page).locator('.preview img')).toHaveAttribute('src', /^blob:/);
  await save(page);
  const picture = page.locator('.portrait img');
  await expect(picture).toHaveAttribute('src', /size=512&v=uploaded/);
  await page.getByRole('link', { name: 'Autori', exact: true }).click();
  await expect(page.locator('dl.summary dd').nth(1)).toHaveText('1');
  await expect(page.locator('main img').first()).toHaveAttribute('src', /size=256&v=uploaded/);
  await page.getByRole('link', { name: 'Ada North' }).click();
  await open(page);
  await dialog(page).getByRole('button', { name: 'Togli la foto' }).click();
  await save(page);
  await expect(page.locator('.portrait [data-initials]')).toHaveAttribute('data-initials', 'AN');
  expect(changes).toEqual([]);
});

test.describe('form errors', () => {
  test.use({ expectedErrors: [/status of 422/] });
  test('invalid file and rejected name keep the draft open on a phone', async ({ page }) => {
    await editable(page);
    await page.setViewportSize({ width: 320, height: 640 });
    await open(page);
    await dialog(page)
      .locator('input[type=file]')
      .setInputFiles({ name: 'bad.txt', mimeType: 'text/plain', buffer: Buffer.from('bad') });
    await expect(page.getByText(/Immagine non valida/)).toBeVisible();
    await page.route('**/api/audiobooks/authors/1', (route) =>
      route.fulfill({
        status: 422,
        json: { error: { code: 'invalid_request', message: 'a name has at most 200 characters' } }
      })
    );
    await nameField(page).fill('A. North');
    await save(page);
    await expect(nameField(page)).toHaveAccessibleDescription('Al massimo 200 caratteri.');
    await expect(nameField(page)).toHaveValue('A. North');
    expect(
      await dialog(page)
        .locator('.dialog-body')
        .evaluate((el) => el.scrollWidth - el.clientWidth)
    ).toBe(0);
    await checkA11y(page);
  });
});
