import { resolve } from '$app/paths';

export const tabs = ['preferences', 'library', 'configuration', 'services', 'users'] as const;
export type Tab = (typeof tabs)[number];

/** The catch-all parameter is decoded by the router. Only Library has subpages. */
export function settingsRoute(
  section: string,
  admin: boolean,
  music = false
): { tab: Tab; health?: boolean; redirect?: string } {
  if (!section || section === 'preferences') return { tab: 'preferences' };
  const tab = section.startsWith('library/') ? 'library' : section;
  if (tab !== 'library' && tab !== 'configuration' && tab !== 'users' && tab !== 'services') {
    return { tab: 'preferences', redirect: settingsHref('') };
  }
  if (!admin) return { tab: 'preferences', redirect: settingsHref('preferences') };
  if (section === 'library/health') {
    return music ? { tab, health: true } : { tab, redirect: settingsHref('library') };
  }
  return { tab };
}

export function settingsHref(tab: Tab | '', rest = ''): string {
  const section = rest ? `${tab}/${rest}` : tab;
  return resolve('/(app)/settings/[...section]', { section });
}

export type LibraryRoot = 'music' | 'audiobooks';

/** Segments after /settings/library. Names are decoded once by SvelteKit. */
export function folderRoute(section: string): { root: LibraryRoot | null; names: string[] } {
  const [, root, ...names] = section.split('/');
  return root === 'music' || root === 'audiobooks' ? { root, names } : { root: null, names: [] };
}
