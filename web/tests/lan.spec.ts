import { checkA11y, expect, homeHeading, test } from './fixtures';
import { user } from './user';

// Sign-in over plain HTTP at an address of the home network: there browsers send no
// `Sec-Fetch-Site`, only `Origin`. The page opens at such an address; each of its requests goes on
// to the test server with the `Host` of that address, as the browser sent it.
test.use({ locale: 'it-IT' });

// The event stream does not go through: a route waits for the end of a body.
test.use({ expectedErrors: [/\/api\/events|ERR_FAILED|NS_ERROR|Failed to load/] });

test('signs in over plain HTTP at an address of the home network', async ({ page, baseURL }) => {
  const server = new URL(baseURL!);
  const lan = `melodico.lan:${server.port}`;
  await page.route(`http://${lan}/**`, async (route) => {
    const url = new URL(route.request().url());
    if (url.pathname === '/api/events') return route.abort();
    url.host = server.host;
    const headers = { ...(await route.request().allHeaders()), host: lan };
    const response = await route.fetch({ url: url.href, headers, maxRedirects: 0 });
    // WebKit may never commit a navigation with COOP (fixtures.ts, withoutCoop).
    const answer = response.headers();
    delete answer['cross-origin-opener-policy'];
    await route.fulfill({ response, headers: answer });
  });

  await page.goto(`http://${lan}/login`);
  await expect(page.getByRole('heading', { level: 1, name: 'Accedi' })).toBeVisible();
  await page.getByLabel('Nome utente').fill(user.username);
  await page.getByLabel('Password', { exact: true }).fill(user.password);
  await page.getByRole('button', { name: 'Accedi', exact: true }).click();
  await expect(page.getByRole('heading', { level: 1, name: homeHeading })).toBeVisible();
  await checkA11y(page);
});
