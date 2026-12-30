import { createQuery } from '@tanstack/svelte-query';
import { tick } from 'svelte';
import { api, ApiError, body, keys, queryClient } from '../api';
import type { components } from '../api/schema';
import { toast } from '../components/toast.svelte';
import { m } from '../paraglide/messages';

// The settings page: the settings of the UI and the server as an admin sees it
// (docs/settings.md).

export type Settings = components['schemas']['Settings'];
export type SettingsChange = components['schemas']['SettingsChange'];
export type ServerAdminInfo = components['schemas']['ServerAdminInfo'];

/** `settings.changed` makes it stale. Only for an admin: anyone else gets a 403. */
export const settingsQuery = (admin: () => boolean) =>
  createQuery(() => ({
    queryKey: keys.settings,
    queryFn: async () => body(await api.GET('/api/admin/settings')),
    enabled: admin()
  }));

/** The server as an admin sees it: under `keys.jobs`, so the end of a backup or an export refreshes it. */
export const serverKey = [...keys.jobs, 'server'];
export const adminServerQuery = (admin: () => boolean) =>
  createQuery(() => ({
    queryKey: serverKey,
    queryFn: async () => body(await api.GET('/api/server/info')),
    enabled: admin()
  }));

/**
 * The space the data folder takes, apart: the server walks every file of `data_dir` for it, so it is
 * not refreshed by every job (`keys.jobs`) or every focus of the window, and the app shell never asks.
 */
export const dataUsedQuery = (admin: () => boolean) =>
  createQuery(() => ({
    queryKey: ['data-used'],
    queryFn: async () => {
      const info = body(
        await api.GET('/api/server/info', { params: { query: { data_used: true } } })
      );
      return info.admin?.data_used ?? null;
    },
    staleTime: 5 * 60_000,
    enabled: admin()
  }));

/**
 * The state of each connection, checked by the server at each request: when the section opens and
 * with "Verifica di nuovo", never at intervals or on focus, and never kept for the next opening.
 */
export const connectionsQuery = (admin: () => boolean) =>
  createQuery(() => ({
    queryKey: ['connections'],
    queryFn: async () => body(await api.GET('/api/admin/connections')),
    enabled: admin(),
    gcTime: 0,
    retry: false,
    refetchOnWindowFocus: false,
    refetchOnReconnect: false
  }));

/** Render the field descriptions before moving focus to the first invalid input. */
export function validSchedule(event: SubmitEvent): boolean {
  const form = event.currentTarget as HTMLFormElement;
  if (form.checkValidity()) return true;
  toast(m.settings_invalid());
  void tick().then(() => form.querySelector<HTMLInputElement>('input:invalid')?.focus());
  return false;
}

/** Saves the sections of `change`; true when the server took them. A refused value gets a toast. */
export async function saveSettings(change: SettingsChange): Promise<boolean> {
  try {
    queryClient.setQueryData(
      keys.settings,
      body(await api.PUT('/api/admin/settings', { body: change }))
    );
    if (change.export_existing) void queryClient.invalidateQueries({ queryKey: keys.jobs });
    toast(m.settings_saved());
    return true;
  } catch (error) {
    if (error instanceof ApiError && error.code === 'job_running') toast(m.settings_job_running());
    else if (error instanceof ApiError && error.status === 422) toast(m.settings_invalid());
    // A 403 has its toast already (api/errors.ts).
    else if (!(error instanceof ApiError && error.status === 403)) toast(m.save_failed());
    return false;
  }
}

/** Starts a scan, a backup or an export now, and says so; one already running says that instead. */
export async function startJob(
  request:
    | '/api/library/scan'
    | '/api/admin/backup'
    | '/api/admin/export'
    | {
        path: '/api/admin/library/confirm-removal' | '/api/admin/audiobooks/confirm-removal';
        jobId: number;
        days?: number | null;
      },
  started: string
): Promise<void> {
  try {
    if (typeof request === 'string') await api.POST(request);
    else
      await api.POST(request.path, { body: { job_id: request.jobId, missing_days: request.days } });
    toast(started);
  } catch (error) {
    if (error instanceof ApiError && error.code === 'job_running') toast(m.settings_job_running());
    else if (error instanceof ApiError && error.status === 409 && typeof request !== 'string')
      toast(m.removal_stale());
    else if (!(error instanceof ApiError && error.status === 403)) toast(m.settings_job_failed());
  }
  await queryClient.invalidateQueries({ queryKey: keys.jobs });
}

/** A time of the server in seconds since 1970, as a date. */
export const fromSeconds = (seconds: number) => new Date(seconds * 1000);
