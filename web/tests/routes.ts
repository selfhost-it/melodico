import { homeHeading } from './fixtures';

/** The routes of the app, for the tests that open each one: routes.spec.ts, narrow.spec.ts. */
// [path, title of the document, heading when it is not the title]
export const routes: [string, string, RegExp?][] = [
  ['/', 'Home', homeHeading],
  ['/albums', 'Album'],
  ['/artists', 'Artisti'],
  ['/tracks', 'Brani'],
  ['/folders', 'Cartelle'],
  ['/folders/Pittori', 'Cartelle'],
  ['/playlists', 'Playlist'],
  ['/playlists/7/rules', 'Regole della playlist'],
  ['/playlists/new-smart', 'Nuova playlist smart'],
  ['/radio', 'Radio'],
  ['/audiobooks', 'Audiolibri'],
  ['/audiobooks/7', 'Audiolibro'],
  ['/settings', 'Impostazioni'],
  ['/settings/library', 'Impostazioni'],
  ['/users', 'Utenti'],
  ['/profile', 'Profilo e preferenze'],
  ['/login', 'Accedi']
];
