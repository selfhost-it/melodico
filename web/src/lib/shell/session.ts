import { goto } from '$app/navigation';
import { resolve } from '$app/paths';
import { createQuery } from '@tanstack/svelte-query';
import { api, connectEvents, keys, queryClient } from '../api';
import type { components } from '../api/schema';
import { stopPlayer } from '../player/app';
import { setRestoreJob } from '../settings/restore-session.svelte';

// The data the shell needs on every page: the signed-in user, their preferences and what
// the server tells about itself. Call the query functions while a component starts.

export type Me = components['schemas']['Me'];
export type Prefs = components['schemas']['Prefs'];
/** What the server has on (`features` of the server info): Deezer, the radio, the AI. */
export type Features = components['schemas']['Features'];

/** The body of an answer: the client throws on every answer that is not ok (api/client.ts). */
const body = <T>(answer: { data?: T }) => answer.data as T;

/**
 * The signed-in user; without a session the client opens the sign-in page. `enabled`: asked only
 * while it returns true, as the shell does until it knows that a session exists.
 */
export const meQuery = (enabled = () => true) =>
  createQuery(() => ({
    queryKey: keys.me,
    queryFn: async () => body(await api.GET('/api/auth/me')),
    staleTime: Infinity,
    enabled: enabled()
  }));

export const prefsQuery = (enabled = () => true) =>
  createQuery(() => ({
    queryKey: keys.prefs,
    queryFn: async () => body(await api.GET('/api/me/prefs')),
    staleTime: Infinity,
    enabled: enabled()
  }));

/**
 * The scan running and the last one: `job.finished` makes it stale (`keys.jobs`). With `poll`, also
 * read again every 2 s until a scan has ended, for the setup, which may run without the events.
 */
export const scanKey = [...keys.jobs, 'scan'];
export const scanQuery = (poll = false) =>
  createQuery(() => ({
    queryKey: scanKey,
    queryFn: async () => body(await api.GET('/api/library/scan')),
    refetchInterval: (query) =>
      poll && (query.state.data?.running || !query.state.data?.last) ? 2000 : false
  }));

export const serverQuery = () =>
  createQuery(() => ({
    queryKey: keys.server,
    queryFn: async () => body(await api.GET('/api/server/info')),
    staleTime: Infinity
  }));

/** The saves in flight: each starts after the one before, so the last change wins. */
let saving = Promise.resolve();
let changes = 0;

/**
 * Saves a change of the preferences. The screen follows at once. PUT replaces them all, so the others
 * are read again first: another device or tab may have changed them since this page loaded them. If
 * the server refuses, the preferences load again.
 */
export function savePrefs(change: Partial<Prefs>): Promise<void> {
  const shown = queryClient.getQueryData<Prefs>(keys.prefs);
  if (shown) queryClient.setQueryData(keys.prefs, { ...shown, ...change });
  const mine = ++changes;
  saving = saving.then(async () => {
    try {
      const next = { ...body(await api.GET('/api/me/prefs')), ...change };
      const saved = body(await api.PUT('/api/me/prefs', { body: next }));
      // A later change already shows; its own save brings the rest.
      if (mine === changes) queryClient.setQueryData(keys.prefs, saved);
    } catch {
      await queryClient.invalidateQueries({ queryKey: keys.prefs });
    }
  });
  return saving;
}

let stopEvents: (() => void) | undefined;

/**
 * Listens to the events of the server while the shell is on screen; returns the function that stops.
 * When the stream drops, `GET /api/auth/me` tells whether the session has ended: its 401 opens the
 * sign-in page (api/errors.ts), as a session ended from another device or by an admin.
 */
export function listen(): () => void {
  stopEvents?.();
  const stop = connectEvents(queryClient, undefined, () => {
    api.GET('/api/auth/me').catch(() => {});
  });
  stopEvents = stop;
  return () => {
    stop();
    if (stopEvents === stop) stopEvents = undefined;
  };
}

/**
 * Ends the session and opens the sign-in page. The events stop first: the server ends their stream at
 * the sign-out, and connecting again would only get a 401. The player stops while the session still
 * exists, so the server hears it.
 */
export async function signOut(): Promise<void> {
  stopEvents?.();
  stopEvents = undefined;
  await stopPlayer();
  await api.POST('/api/auth/logout');
  setRestoreJob(undefined);
  await goto(resolve('/(auth)/login'));
  // After the shell has gone: its queries would load again, without a session.
  queryClient.clear();
}
