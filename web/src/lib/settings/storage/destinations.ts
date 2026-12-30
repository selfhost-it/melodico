import type { components } from '../../api/schema';
import { m } from '../../paraglide/messages';
import type { LibraryRoot } from '../tabs';
import { folderOf } from './status';

export type Storage = components['schemas']['StorageSettings'];
export type Destination = components['schemas']['StorageDestination'];
export type Category = keyof Storage['music'];
export type Change = { library: LibraryRoot; category: Category; destination: Destination };

export const categoryLabels = {
  metadata: m.storage_metadata,
  covers: m.storage_covers,
  lyrics: m.storage_lyrics
};
export const destinationName = (library: LibraryRoot, value: Destination) =>
  value === 'data' ? m.settings_lyrics_data() : folderOf(library);

export function categories(library: LibraryRoot): Category[] {
  return library === 'music' ? ['metadata', 'covers', 'lyrics'] : ['metadata', 'covers'];
}

export function savedDestination(storage: Storage, library: LibraryRoot, category: Category) {
  return category === 'lyrics' ? storage.music.lyrics : storage[library][category];
}

/** Re-evaluate the pending patch on every refresh, including changes by another administrator. */
export function changedCategories(
  storage: Storage,
  draft: Change[],
  roots: LibraryRoot[]
): Change[] {
  return draft.filter(
    ({ library, category, destination }) =>
      roots.includes(library) &&
      categories(library).includes(category) &&
      savedDestination(storage, library, category) !== destination
  );
}

export function storageChange(changes: Change[]): components['schemas']['StorageChange'] {
  const patch: components['schemas']['StorageChange'] = {};
  for (const { library, category, destination } of changes) {
    patch[library] = { ...patch[library], [category]: destination };
  }
  return patch;
}

export function categoryHint(library: LibraryRoot, category: Category, folder: boolean) {
  if (library === 'audiobooks') {
    if (category === 'covers')
      return folder ? m.storage_books_covers_file() : m.storage_books_covers_hint();
    return folder ? m.storage_books_metadata_file() : m.storage_books_metadata_hint();
  }
  if (category === 'lyrics') return folder ? m.storage_lyrics_file() : m.storage_lyrics_hint();
  if (category === 'covers')
    return folder ? m.storage_music_covers_file() : m.storage_music_covers_hint();
  return folder ? m.storage_music_metadata_file() : m.storage_music_metadata_hint();
}
