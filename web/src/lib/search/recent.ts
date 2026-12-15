/** How many recent searches the palette keeps. */
const MAX = 5;

const key = (user: number) => `melodico.search.recent.${user}`;

/** `list` with `query` first, once whatever its case, at most MAX long. */
export function remember(list: string[], query: string): string[] {
  const q = query.trim();
  if (!q) return list;
  return [q, ...list.filter((r) => r.toLowerCase() !== q.toLowerCase())].slice(0, MAX);
}

/** The recent searches of `user` in this browser: they stay in its local storage, never on the server. */
export function loadRecent(user: number): string[] {
  try {
    const list: unknown = JSON.parse(localStorage.getItem(key(user)) ?? '[]');
    return Array.isArray(list) ? list.filter((q) => typeof q === 'string').slice(0, MAX) : [];
  } catch {
    return [];
  }
}

export function saveRecent(user: number, list: string[]): void {
  try {
    localStorage.setItem(key(user), JSON.stringify(list));
  } catch {
    // Storage off or full: the palette works without its history.
  }
}
