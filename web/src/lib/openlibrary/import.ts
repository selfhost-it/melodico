import { api, queryClient } from '../api';
import { cancelInitialBooks, invalidations } from '../api/queries';
import type { AudiobookDetail } from '../audiobooks/types';
import { m } from '../paraglide/messages';
import type { ImportRequest } from './openlibrary';

export function refreshRequest(previous: NonNullable<AudiobookDetail['import']>): ImportRequest {
  const { work_id, edition_id, mode, use_cover } = previous;
  return {
    work_id,
    edition_id,
    mode: mode === 'fill' ? 'fill' : 'replace',
    use_cover,
    refresh: true
  };
}

export async function undoBook(id: number, revision: string) {
  await api.DELETE('/api/audiobooks/{id}/openlibrary/import', {
    params: { path: { id } },
    body: { revision }
  });
  refreshBooks();
}

function refreshBooks() {
  cancelInitialBooks(queryClient);
  for (const queryKey of invalidations['library.changed'])
    void queryClient.invalidateQueries({ queryKey });
}

export async function importBook(id: number, body: ImportRequest) {
  const { data } = await api.POST('/api/audiobooks/{id}/openlibrary/import', {
    params: { path: { id } },
    body
  });
  refreshBooks();

  if (!data) return;
  return { revision: data.revision, message: message(data, body) };
}

function message(
  data: { cover_failed: boolean; cover: boolean; title: string },
  body: ImportRequest
) {
  if (data.cover_failed) return m.openlibrary_cover_failed();
  if (body.refresh) return m.openlibrary_refreshed();
  return data.cover
    ? m.openlibrary_imported_cover({ title: data.title })
    : m.openlibrary_imported({ title: data.title });
}
