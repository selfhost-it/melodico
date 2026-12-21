import { createQuery } from '@tanstack/svelte-query';
import { api, keys } from '../api';
import type { LibraryRoot } from '../settings/tabs';

/** Shared by the tree, totals and current listing. Root names never enter the API path. */
export function folderQuery(
  root: () => LibraryRoot | null,
  path: () => string,
  enabled: () => boolean = () => true
) {
  return createQuery(() => {
    const library = root();
    const relative = path();
    const params = { query: { path: relative } };
    return {
      queryKey: [...keys.folders, library, relative],
      queryFn: async () =>
        library === 'audiobooks'
          ? { books: (await api.GET('/api/folders/audiobooks', { params })).data! }
          : { music: (await api.GET('/api/folders', { params })).data! },
      enabled: !!library && enabled()
    };
  });
}
