import { createQuery, keepPreviousData } from '@tanstack/svelte-query';
import { api, keys } from '../api';
import type { components } from '../api/schema';
import { allArtists } from '../artists/list';
import type { SmartRules } from './rules';

export type SmartPreview = components['schemas']['SmartPreview'];

/** The genres of the library, by name, for the menus of the rules. */
export const genresQuery = () =>
  createQuery(() => ({
    queryKey: keys.genres,
    queryFn: async () => (await api.GET('/api/genres')).data ?? []
  }));

/** Every main artist, by name, for the menu of the rule "Artista". */
export const artistNamesQuery = (enabled: () => boolean = () => true) =>
  createQuery(() => ({
    queryKey: [...keys.artists, 'names'],
    queryFn: () => allArtists('name'),
    enabled: enabled()
  }));

/** The summary of the library, for its tracks: "di 4.812 brani". Shared with the library pages. */
export const librarySummaryQuery = () =>
  createQuery(() => ({
    queryKey: [...keys.library, 'summary'],
    queryFn: async () => (await api.GET('/api/library/summary')).data!
  }));

/** The rules sent to the preview, as JSON, with the keys of their rows in the editor. */
export type Sent = { rules: string; keys: number[] };

/**
 * What the rules of `sent` give now with the data of the user: the first `limit` tracks and the
 * counts, with the keys of the rows the counts belong to. While the next answer comes, the last one
 * stays on screen. `playlist` is the one being edited.
 */
export const previewQuery = (
  sent: () => Sent,
  limit: () => number,
  playlist: () => number | undefined
) =>
  createQuery(() => {
    const { rules, keys } = sent();
    return {
      queryKey: ['smart-preview', rules, keys, limit(), playlist()],
      queryFn: async (): Promise<SmartPreview & { keys: number[] }> => {
        const { data } = await api.POST('/api/smart/preview', {
          params: { query: { limit: limit(), playlist: playlist() } },
          body: JSON.parse(rules) as SmartRules
        });
        return { ...data!, keys };
      },
      placeholderData: keepPreviousData,
      retry: false
    };
  });
