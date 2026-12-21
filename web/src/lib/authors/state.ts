const sorts = ['name', 'heard', 'added'] as const;

export type AuthorsState = {
  sort: (typeof sorts)[number];
  genre: string | null;
  view?: 'grid' | 'list';
};

export function readState(params: Pick<URLSearchParams, 'get'>): AuthorsState {
  return {
    sort: sorts.find((s) => s === params.get('sort')) ?? 'name',
    genre: params.get('genre') || null,
    view: params.get('view') === 'list' ? 'list' : undefined
  };
}

export function writeState({ sort, genre, view }: AuthorsState): string {
  const params = new URLSearchParams();
  if (sort !== 'name') params.set('sort', sort);
  if (genre) params.set('genre', genre);
  if (view === 'list') params.set('view', view);
  const query = params.toString();
  return query ? `?${query}` : '';
}
