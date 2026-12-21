import type { Page } from '@playwright/test';
import type { components } from '../src/lib/api/schema';

type Schema = components['schemas'];
const profile = '**/api/audiobooks/authors/1';

export const searchRoute = profile + '/openlibrary/search';
export const bio = 'Ada North writes stories about the sea.';
const portrait =
  '<svg xmlns="http://www.w3.org/2000/svg" width="160" height="160"><rect width="160" height="160" fill="#435676"/><circle cx="80" cy="58" r="36" fill="#e2bb90"/><circle cx="80" cy="163" r="62" fill="#d6804a"/></svg>';

export async function fakeAuthor(page: Page, enabled = true, secure = false) {
  const provider = { photoFailed: false };
  const searches: Schema['OpenLibraryAuthorSearchRequest'][] = [];
  const links: Schema['OpenLibraryAuthorLink'][] = [];
  const author = {
    id: 1,
    tag_name: 'Ada North',
    name: 'A. North',
    image: null as string | null,
    linked: false
  };
  await page.route('**/api/server/info', async (route) => {
    const response = await route.fetch();
    const json = await response.json();
    await route.fulfill({
      response,
      json: {
        ...json,
        secure_context: secure,
        features: { ...json.features, openlibrary: enabled }
      }
    });
  });
  await page.route('**/api/audiobooks/authors', (route) =>
    route.fulfill({ json: { items: [author] } })
  );
  await page.route(profile, (route) => route.fulfill({ json: author }));
  await page.route(searchRoute, (route) => {
    const body = route.request().postDataJSON();
    searches.push(body);
    const total = body.q === 'none' ? 0 : body.q === 'many' ? 11 : 2;
    const start = (body.page - 1) * 10;
    const results = Array.from({ length: Math.min(10, total - start) }, (_, i) => ({
      id: 'OL' + (start + i + 1) + 'A',
      name:
        start + i === 0
          ? 'Ada M. North'
          : start + i === 1
            ? 'Ada North'
            : 'A. North ' + (start + i + 1),
      birth_date: '1940',
      death_date: '2021',
      top_work: 'The Lighthouse',
      work_count: 24,
      alternate_names: ['A. North', 'Ada N.', 'Third alias']
    }));
    return route.fulfill({ json: { query: body.q, total, page: body.page, results } });
  });
  await page.route(profile + '/openlibrary', (route) => {
    const body = route.request().postDataJSON();
    links.push(body);
    author.linked = true;
    if (!provider.photoFailed) author.image = body.author_id === 'OL2A' ? 'photo' : null;
    return route.fulfill({
      json: {
        name: body.author_id === 'OL2A' ? 'Ada North' : 'Ada M. North',
        photo: provider.photoFailed ? null : author.image,
        photo_failed: provider.photoFailed,
        bio
      }
    });
  });
  await page.route(profile + '/metadata', (route) => route.fulfill({ json: { bio } }));
  await page.route(profile + '/image?**', (route) =>
    route.fulfill({ contentType: 'image/svg+xml', body: portrait })
  );
  return { searches, links, provider };
}
