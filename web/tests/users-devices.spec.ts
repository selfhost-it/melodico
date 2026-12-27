import { newUser, revocation, signInAs } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { removesInTurn } from './row-focus';
import { openCard } from './users';

test.use({ locale: 'it-IT' });
const origin = { 'sec-fetch-site': 'same-origin' };

test('a link for a new password, and the devices signed out', async ({
  page,
  playwright,
  baseURL,
  browserName
}) => {
  const name = await newUser(page, `dispositivi-${browserName}`);
  // An API client alone, with no page: one browser process less on the machine.
  const phone = { request: await playwright.request.newContext({ baseURL }) };
  await signInAs(phone, name);
  // The clipboard of the test: the browsers grant its permission differently (keys.spec.ts).
  await page.addInitScript(() => {
    const clipboard = {
      writeText: async (text: string) =>
        void ((window as { copied?: string } & Window).copied = text)
    };
    Object.defineProperty(navigator, 'clipboard', { value: clipboard, configurable: true });
  });
  await openCard(page, name);

  await page.getByRole('button', { name: 'Link per una nuova password' }).click();
  await expect(
    page.getByText(`Link creato: valido 24 ore. Copialo e mandalo a ${name}.`)
  ).toBeVisible();
  const link = page.getByLabel('Link per la nuova password');
  await expect(link).toHaveValue(/^https?:\/\/.+\/reset-password\//);
  await page.getByRole('button', { name: 'Copia', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Copiato', exact: true })).toBeVisible();
  expect(await page.evaluate(() => (window as { copied?: string } & Window).copied)).toBe(
    await link.inputValue()
  );

  const devices = page.getByRole('region', { name: 'Dispositivi connessi' });
  await expect(devices.getByRole('listitem')).not.toHaveCount(0);
  await checkA11y(page);
  await devices.getByRole('button', { name: 'Disconnetti da tutti i dispositivi' }).press('Enter');
  await expect(page.getByText(`${name} è stato disconnesso da tutti i dispositivi.`)).toBeVisible();
  await expect(devices.getByText('Nessun dispositivo connesso.')).toBeVisible();
  // The button is gone too: the focus goes to the title.
  await expect(devices.getByRole('heading')).toBeFocused();
  expect((await phone.request.get('/api/auth/me')).status()).toBe(401);
  await phone.request.dispose();
});

test('one device signed out at a time, from the keyboard: an app key, which asks first, then a session', async ({
  page,
  playwright,
  baseURL,
  browserName
}) => {
  const name = await newUser(page, `uno-${browserName}`);
  const phone = { request: await playwright.request.newContext({ baseURL }) };
  await signInAs(phone, name);
  const app = `Substreamer ${browserName}`;
  const created = await phone.request.post('/api/me/app-keys', {
    data: { name: app },
    headers: origin
  });
  expect(created.status()).toBe(201);
  const { key } = (await created.json()) as { key: string };
  await openCard(page, name);

  const rows = page.getByRole('region', { name: 'Dispositivi connessi' }).getByRole('listitem');
  await expect(rows.filter({ hasText: app })).toHaveCount(1);
  const before = await rows.count();
  const ping = async () => {
    const answer = await phone.request.get(`/rest/ping?f=json&v=1.16.1&c=e2e&apiKey=${key}`);
    return (await answer.json())['subsonic-response'].status;
  };
  const end = rows.getByRole('button', { name: `Disconnetti ${app}` });
  const confirm = await revocation(page, end, app);
  expect(await ping()).toBe('ok');
  await confirm.getByRole('button', { name: 'Revoca' }).press('Enter');
  await expect(page.getByText(`Disconnesso: ${app}.`)).toBeVisible();
  await expect(rows).toHaveCount(before - 1);
  expect(await ping()).toBe('failed');

  // A session: its name is the browser of the client, or "Dispositivo sconosciuto".
  const session = rows.first().getByRole('button', { name: /^Disconnetti / });
  const device = (await session.getAttribute('aria-label'))!.replace(/^Disconnetti /, '');
  await session.focus();
  await page.keyboard.press('Enter');
  await expect(page.getByText(`Disconnesso: ${device}.`)).toBeVisible();
  await expect(rows).toHaveCount(before - 2);
  await checkA11y(page);
  await phone.request.dispose();
});

test('after a device is signed out the focus goes to the next row', async ({
  page,
  browserName
}) => {
  const name = await newUser(page, `fuoco-${browserName}`);
  // With the session of this sign-in, three devices.
  for (const app of ['Feishin', 'Symfonium']) {
    const made = await page.request.post('/api/me/app-keys', {
      data: { name: app },
      headers: origin
    });
    expect(made.status()).toBe(201);
  }
  await openCard(page, name);
  const panel = page.getByRole('region', { name: 'Dispositivi connessi' });
  await removesInTurn(page, panel, async (label) => {
    if (/Feishin|Symfonium/.test(label))
      await page.getByRole('dialog').getByRole('button', { name: 'Revoca' }).press('Enter');
  });
  await expect(panel.getByText('Nessun dispositivo connesso.')).toBeVisible();
});
