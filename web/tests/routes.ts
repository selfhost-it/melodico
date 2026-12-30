import { homeHeading } from './fixtures';

/** The routes of the app, for the tests that open each one: routes.spec.ts, narrow.spec.ts. */
// [path, title of the document, heading when it is not the title]
export const routes: [string, string, RegExp?][] = [
  ['/', 'Home', homeHeading],
  ['/albums', 'Album'],
  ['/artists', 'Artisti'],
  ['/tracks', 'Brani'],
  ['/settings/library/music/Pittori', 'Impostazioni'],
  ['/settings/library/audiobooks', 'Impostazioni'],
  ['/playlists', 'Playlist'],
  ['/playlists/7/rules', 'Regole della playlist'],
  ['/playlists/new-smart', 'Nuova playlist smart'],
  ['/radio', 'Radio'],
  ['/audiobooks', 'Audiolibri'],
  ['/authors', 'Autori'],
  ['/authors/1', 'Ada North'],
  ['/audiobooks/7', 'Audiolibro'],
  ['/settings', 'Impostazioni'],
  ['/settings/configuration', 'Impostazioni'],
  ['/settings/library', 'Impostazioni'],
  ['/settings/users', 'Impostazioni'],
  ['/settings/services', 'Impostazioni'],
  ['/settings/preferences', 'Impostazioni'],
  ['/login', 'Accedi']
];
