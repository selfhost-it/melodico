import type { Page } from '@playwright/test';
import type { components } from '../src/lib/api/schema';
import { newUser } from './accounts';
import { expect } from './fixtures';

type Schema = components['schemas'];
export const plot = 'La luce del faro taglia la nebbia. Una barca appare fra le onde. '
  .repeat(10)
  .trim();

function edition(n: number): Schema['BookEdition'] {
  return {
    id: 'OL' + n + 'M',
    title: 'Il faro',
    publish_date: String(1980 + n),
    publishers: ['Litorale'],
    languages: ['ita'],
    isbn_13: ['9780140328721'],
    isbn_10: [],
    cover_ids: [],
    external_ids: {},
    fetched_at: 1
  };
}

// Intercept all three operations even when only the first step is under test.
export async function fakeLibrary(page: Page, enabled = true, covered = false, secure = false) {
  const searches: Schema['OpenLibrarySearchRequest'][] = [];
  const previews: Schema['OpenLibraryPreviewRequest'][] = [];
  const imports: Schema['OpenLibraryImportRequest'][] = [];
  const provider = { failCover: false, plot };
  let savedPlot = plot;
  let saved: Schema['AudiobookImport'] | null = null;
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
  await page.route('**/api/audiobooks/*/cover?**', (route) =>
    route.fulfill({ contentType: 'image/png', path: 'static/icon-192.png' })
  );
  await page.route('**/api/openlibrary/covers/*?**', (route) =>
    route.fulfill({ contentType: 'image/png', path: 'static/icon-192.png' })
  );
  await page.route(/\/api\/audiobooks\/\d+$/, async (route) => {
    const response = await route.fetch();
    const json = await response.json();
    if (covered) {
      json.book.cover_hash = 'cover';
      json.book.ambient_color = '#602020';
    }
    if (saved) {
      json.import = saved;
      if (saved.cover_imported) {
        json.book.cover_hash = 'imported';
        json.book.ambient_color = '#202060';
      }
      json.book.description = savedPlot;
    }
    await route.fulfill({ response, json });
  });
  await page.route('**/api/audiobooks/*/openlibrary/search', async (route) => {
    const body = route.request().postDataJSON();
    searches.push(body);
    const query = body.q || 'The Lighthouse Ada';
    const isbn = query === '9780140328721';
    const total = isbn ? 1 : query === 'none' ? 0 : query === 'many' ? 11 : 3;
    const current = body.page ?? 1;
    const results = Array.from({ length: Math.min(10, total - 10 * (current - 1)) }, (_, i) => {
      const n = 10 * (current - 1) + i + 1;
      return {
        id: 'OL' + n + 'W',
        title: n === 1 ? 'Il faro' : 'Il faro ' + n,
        subtitle: 'La notte in mare',
        authors: [{ name: 'Ada Costa', id: 'OL4A' }],
        first_publish_year: 1980,
        edition_count: 51,
        cover_id: n === 3 ? null : 93,
        languages: ['ita', 'eng', 'ger'],
        edition_id: isbn ? 'OL2M' : null
      };
    });
    await route.fulfill({
      json: { query, total, page: current, results } satisfies Schema['OpenLibrarySearch']
    });
  });
  await page.route('**/api/audiobooks/*/openlibrary/preview', async (route) => {
    const body = route.request().postDataJSON();
    previews.push(body);
    const offset = body.editions_offset ?? 0;
    const json: Schema['OpenLibraryPreview'] = {
      work: {
        id: body.work_id,
        title: 'Il faro',
        first_publish_year: 1980,
        author_ids: ['OL4A'],
        cover_ids: [],
        links: [],
        subjects: [],
        fetched_at: 1
      },
      editions: { total: 51, offset, items: offset ? [edition(51)] : [edition(1), edition(2)] },
      mode: body.mode,
      cover_id: body.work_id === 'OL3W' ? null : body.edition_id ? 94 : 93,
      fields: [
        {
          field: 'authors',
          file: 'Ada',
          provider: 'Ada Costa',
          outcome: body.mode === 'fill' ? 'kept' : 'replaced'
        },
        { field: 'year', file: '1980', provider: '1980', outcome: 'same' },
        { field: 'description', file: null, provider: provider.plot, outcome: 'added' }
      ]
    };
    await route.fulfill({ json });
  });
  await page.route('**/api/audiobooks/*/openlibrary/import', async (route) => {
    const body = route.request().postDataJSON();
    imports.push(body);
    savedPlot = provider.plot;
    const offered = body.work_id !== 'OL3W';
    const applied = offered && body.use_cover && !provider.failCover;
    const restore = offered && !body.use_cover;
    saved = {
      ...body,
      use_cover: offered ? body.use_cover : (saved?.use_cover ?? !covered),
      cover_imported: applied || (!restore && !!saved?.cover_imported),
      provider: 'openlibrary',
      work_title: 'Il faro',
      imported_at: 1700000000,
      fetched_at: 1700000000
    };
    await route.fulfill({
      json: {
        work_id: body.work_id,
        title: 'Il faro',
        authors: ['Ada Costa'],
        cover: applied,
        linked: 1,
        cover_failed: offered && body.use_cover && provider.failCover
      } satisfies Schema['OpenLibraryImport']
    });
  });
  return { searches, previews, imports, provider };
}

export async function bookPage(
  page: Page,
  enabled = true,
  role: 'admin' | 'user' = 'admin',
  covered = false
) {
  await newUser(page, 'books-ol', role);
  const calls = await fakeLibrary(page, enabled, covered);
  const book = async () =>
    (await (await page.request.get('/api/audiobooks?q=Lighthouse')).json()).items[0];
  await expect.poll(book).toBeTruthy();
  const { id } = await book();
  await page.goto('/audiobooks/' + id);
  await expect(page.locator('h1')).toHaveText('The Lighthouse');
  return calls;
}

export const more = (page: Page) =>
  page.getByRole('button', { name: 'Altre azioni per The Lighthouse' });
export const action = (page: Page) => page.getByRole('menuitem', { name: 'Cerca i metadati' });
export const pill = (page: Page) => page.getByRole('button', { name: 'Cerca i metadati' });
export const button = (page: Page, name: string) =>
  page.getByRole('dialog').getByRole('button', { name, exact: true });

export async function viaMenu(page: Page) {
  await more(page).press('Enter');
  await action(page).press('Enter');
  const panel = page.getByRole('dialog', { name: 'Metadati da Open Library' });
  await expect(panel.getByRole('searchbox')).toBeFocused();
  return panel;
}
