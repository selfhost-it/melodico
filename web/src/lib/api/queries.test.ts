import { QueryClient } from '@tanstack/svelte-query';
import { describe, expect, it } from 'vitest';
import { keys, playsChanged } from './queries';

describe('a play recorded', () => {
  it('makes the album list sorted by plays stale, and only that one', () => {
    const client = new QueryClient();
    const plays = [...keys.albumList, 'plays', null];
    const title = [...keys.albumList, 'title', null];
    client.setQueryData(plays, { pages: [] });
    client.setQueryData(title, { pages: [] });
    playsChanged(client);
    expect(client.getQueryState(plays)?.isInvalidated).toBe(true);
    expect(client.getQueryState(title)?.isInvalidated).toBe(false);
  });
});
