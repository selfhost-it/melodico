import { QueryObserver } from '@tanstack/svelte-query';
import { afterEach, expect, it, vi } from 'vitest';
import { keys, patchTrackLists, queryClient as client } from './queries';

const key = [...keys.trackList, { sort: 'title' }];
const data = { pages: [{ items: [{ id: 1 }] }], pageParams: [undefined] };
const entry = () => client.getQueryCache().find({ queryKey: key })!;

afterEach(() => {
  client.clear();
  vi.useRealTimers();
});

it('drops pages held by a reference to an evicted list, leaving other queries alone', () => {
  client.setQueryData(key, data);
  client.setQueryData(keys.tracks, 12);
  const old = entry();
  client.removeQueries({ queryKey: keys.trackList });
  expect(old.state.data).toBeUndefined();
  expect(client.getQueryData(keys.tracks)).toBe(12);
});

it('keeps pages across a rapid resubscription and clears them after the last view leaves', () => {
  vi.useFakeTimers();
  const observer = new QueryObserver(client, {
    queryKey: key,
    enabled: false,
    gcTime: 0
  });
  const first = observer.subscribe(() => {});
  client.setQueryData(key, data);
  const old = entry();
  first();
  const next = observer.subscribe(() => {});
  vi.runOnlyPendingTimers();
  expect(entry()).toBe(old);
  expect(old.state.data).toBe(data);
  next();
  vi.runOnlyPendingTimers();
  expect(entry()).toBeUndefined();
  expect(old.state.data).toBeUndefined();
});

it('leaves a pending fetch alone until the cache can evict it', async () => {
  vi.useFakeTimers();
  const response = Promise.withResolvers<typeof data>();
  const observer = new QueryObserver(client, {
    queryKey: key,
    queryFn: () => response.promise,
    gcTime: 0
  });
  const unsubscribe = observer.subscribe(() => {});
  const old = entry();
  unsubscribe();
  vi.runOnlyPendingTimers();
  expect(entry()).toBe(old);
  expect(old.state.fetchStatus).toBe('fetching');
  response.resolve(data);
  await old.promise;
  await vi.runAllTimersAsync();
  expect(entry()).toBeUndefined();
  expect(old.state.data).toBeUndefined();
});

it('does not reset an evicted entry still in use by another observer', () => {
  const observer = new QueryObserver(client, { queryKey: key, enabled: false });
  const unsubscribe = observer.subscribe(() => {});
  client.setQueryData(key, data);
  const old = entry();
  client.removeQueries({ queryKey: keys.trackList });
  expect(old.state.data).toBe(data);
  unsubscribe();
});

it('stops at the changed page and ignores both the echo and missing rows', () => {
  const first = { id: 1, rating: 1 };
  const last = { id: 3, rating: 3 };
  const pages = [{ items: [first] }, { items: [last] }];
  const find = vi.spyOn(pages[1].items, 'findIndex');
  const pageParams = [undefined, 'next'];
  client.setQueryData(key, { pages, pageParams });
  const updates = vi.fn();
  const unsubscribe = client.getQueryCache().subscribe(updates);
  const event = { kind: 'track', id: 1, rating: 4 };
  patchTrackLists(client, event);
  patchTrackLists(client, event);
  expect(find).not.toHaveBeenCalled();
  patchTrackLists(client, { ...event, id: 42 });
  const value = client.getQueryData<{ pages: typeof pages; pageParams: typeof pageParams }>(key)!;
  expect(value.pages[0].items[0].rating).toBe(4);
  expect(first.rating).toBe(1);
  expect(value.pages[1]).toBe(pages[1]);
  expect(value.pageParams).toBe(pageParams);
  expect(updates).toHaveBeenCalledTimes(1);
  unsubscribe();
});

it('merges edits during an outstanding fetch, including rows still on the way', async () => {
  const page = { items: [{ id: 1, rating: 3, favorite: false }] };
  const old = { pages: [page], pageParams: [undefined] };
  const fresh = { pages: [page, { items: [{ id: 2, rating: 3 }] }], pageParams: [undefined, 'c'] };
  const response = Promise.withResolvers<typeof fresh>();
  client.setQueryData(key, old);
  const request = client.fetchQuery({ queryKey: key, queryFn: () => response.promise });
  patchTrackLists(client, { kind: 'track', id: 1, rating: 1 });
  patchTrackLists(client, { kind: 'track', id: 1, favorite: true });
  patchTrackLists(client, { kind: 'track', id: 1, rating: 5 });
  patchTrackLists(client, { kind: 'track', id: 2, rating: null });
  response.resolve(fresh);
  await request;
  expect(client.getQueryData(key)).toEqual({
    pages: [
      { items: [{ id: 1, rating: 5, favorite: true }] },
      { items: [{ id: 2, rating: null }] }
    ],
    pageParams: fresh.pageParams
  });
  // A later reload uses the new server values again.
  await client.fetchQuery({ queryKey: key, queryFn: async () => fresh });
  expect(client.getQueryData(key)).toEqual(fresh);
});

it('does not replay changes from a previous fetch after a reset', async () => {
  const response = Promise.withResolvers<typeof data>();
  const request = client.fetchQuery({ queryKey: key, queryFn: () => response.promise });
  patchTrackLists(client, { kind: 'track', id: 1, rating: 1 });
  await client.resetQueries({ queryKey: keys.trackList });
  await expect(request).rejects.toThrow();
  response.resolve(data);
  await client.fetchQuery({ queryKey: key, queryFn: async () => data });
  expect(client.getQueryData(key)).toEqual(data);
});
