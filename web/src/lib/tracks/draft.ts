import type { SmartOrder, SmartRule, SmartRules } from '../smart/rules';
import type { Sorting } from './columns';
import { decades, type Filters } from './filters';

export type Draft =
  | { kind: 'empty' | 'disabled' | 'invalid' }
  | { kind: 'ready'; smart: SmartRules; fallback: boolean };

function smartOrder({ sort, order }: Sorting): SmartOrder | undefined {
  if (sort === 'duration') return order === 'asc' ? 'shortest' : 'longest';
  if (order === 'asc') {
    if (sort === 'title') return 'title';
    if (sort === 'artist') return 'artist_album';
  } else {
    if (sort === 'last') return 'last_played';
    if (sort === 'added' || sort === 'year' || sort === 'rating' || sort === 'plays') return sort;
  }
}

/** Translate the predicates themselves. The list's page, cursor and total never enter the draft. */
export function smartDraft(
  { status, genre, decade, quality }: Filters,
  sorting: Sorting,
  year = new Date().getFullYear()
): Draft {
  if (status === 'disabled') return { kind: 'disabled' };
  const rules: SmartRule[] = [];
  if (status === 'favorites') rules.push({ field: 'favorite', op: 'is', value: true });
  if (status === 'rated') rules.push({ field: 'rating', op: 'gte', value: 1 });
  if (status === 'unplayed') rules.push({ field: 'plays', op: 'never', value: null });
  if (genre !== null) {
    if (!Number.isSafeInteger(genre) || genre <= 0) return { kind: 'invalid' };
    rules.push({ field: 'genre', op: 'is', value: genre });
  }
  if (decade !== null) {
    const available = decades(year);
    if (!available.includes(decade)) return { kind: 'invalid' };
    rules.push({ field: 'year', op: 'gte', value: decade });
    if (decade !== available[0]) rules.push({ field: 'year', op: 'lte', value: decade + 9 });
  }
  if (quality === 'lossless') {
    // Tracks includes Hi-Res under Lossless, whereas smart rules have separate classes.
    rules.push({ field: 'quality', op: 'not', value: 'lossy' });
  } else if (quality) {
    rules.push({ field: 'quality', op: 'is', value: quality });
  }
  if (!rules.length) return { kind: 'empty' };
  const order = smartOrder(sorting);
  return {
    kind: 'ready',
    fallback: !order,
    smart: { v: 1, match: 'all', rules, order: order ?? 'artist_album', limit: null }
  };
}
