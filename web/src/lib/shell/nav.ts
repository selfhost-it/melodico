export type NavGroupKey = 'music' | 'audiobooks';
export type OpenGroups = Record<NavGroupKey, boolean>;

/** Match whole path segments, giving a nested section precedence over its parent. */
export function activeHref(path: string, hrefs: string[]): string | undefined {
  let current: string | undefined;
  for (const href of hrefs) {
    if (path === href) return href;
    if (href !== '/' && path.startsWith(href + '/') && href.length > (current?.length ?? 0)) {
      current = href;
    }
  }
  return current;
}

const key = (user: number) => 'melodico.nav.groups.' + user;

export function loadOpenGroups(user: number): OpenGroups {
  try {
    const saved = JSON.parse(localStorage.getItem(key(user)) ?? 'null');
    if (typeof saved?.music === 'boolean' && typeof saved.audiobooks === 'boolean') {
      return { music: saved.music, audiobooks: saved.audiobooks };
    }
  } catch {
    // Invalid JSON or storage disabled.
  }
  return { music: true, audiobooks: true };
}

export function saveOpenGroups(user: number, open: OpenGroups): void {
  try {
    localStorage.setItem(key(user), JSON.stringify(open));
  } catch {
    // Keep the choice in memory when the browser refuses storage.
  }
}
