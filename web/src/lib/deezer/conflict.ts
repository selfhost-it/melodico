import { ApiError } from '../api/errors';
import { m } from '../paraglide/messages';

export function conflictKind(error: unknown): string | undefined {
  if (!(error instanceof ApiError) || error.status !== 409 || error.code !== 'metadata_conflict')
    return;
  const details = error.details;
  return details &&
    typeof details === 'object' &&
    'kind' in details &&
    typeof details.kind === 'string' &&
    details.kind
    ? details.kind
    : 'metadata';
}

export function conflictTitle(kind: string): string {
  switch (kind) {
    case 'ambiguous':
      return m.sync_ambiguous();
    case 'missing':
      return m.sync_removed_title();
    case 'edition':
      return m.sync_edition_title();
    case 'changed':
    case 'conflict':
      return m.sync_conflict_title();
    default:
      return m.deezer_sync_blocked();
  }
}

export type Resume = { album: number; edition?: number; restore: boolean };

function id(value: string | null): number | undefined {
  const n = Number(value);
  return Number.isSafeInteger(n) && n > 0 ? n : undefined;
}

/** Only identifiers travel to Settings. Returning requires a new comparison and confirmation. */
export function resumeFrom(url: {
  searchParams: Pick<URLSearchParams, 'get'>;
}): Resume | undefined {
  const album = id(url.searchParams.get('deezerAlbum'));
  if (!album) return;
  const restore = url.searchParams.get('restore') === '1';
  return { album, restore, edition: restore ? undefined : id(url.searchParams.get('edition')) };
}
