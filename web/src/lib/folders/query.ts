import { createQuery } from '@tanstack/svelte-query';
import { api, keys } from '../api';

/** `GET /api/folders` for the folder `path` ('' for the music folder), while `enabled`. */
export function folderQuery(path: () => string, enabled: () => boolean = () => true) {
  return createQuery(() => ({
    queryKey: [...keys.folders, path()],
    queryFn: async () =>
      (await api.GET('/api/folders', { params: { query: { path: path() } } })).data!,
    enabled: enabled()
  }));
}
