import { createQuery } from '@tanstack/svelte-query';
import { api, ApiError, keys, queryClient } from '../api';
import type { components } from '../api/schema';
import { toast } from '../components/toast.svelte';
import { m } from '../paraglide/messages';

// The data of the Users page: the API of docs/auth.md, "Users" and "Devices".

export type User = components['schemas']['UserView'];
export type UserList = components['schemas']['UserList'];
export type Device = components['schemas']['DeviceView'];
export type Track = components['schemas']['Track'];

/** The users, what each library holds and the tracks that play; `nowplaying.changed` makes it stale. */
export const usersQuery = (enabled: () => boolean) =>
  createQuery(() => ({
    queryKey: keys.userList,
    queryFn: async () => (await api.GET('/api/admin/users')).data!,
    enabled: enabled()
  }));

/** The devices of user `id`: its sessions and the keys of its apps. */
export const devicesQuery = (id: () => number) =>
  createQuery(() => ({
    queryKey: [...keys.users, id(), 'devices'],
    queryFn: async () =>
      (await api.GET('/api/admin/users/{id}/sessions', { params: { path: { id: id() } } })).data ??
      []
  }));

/** Loads the users and their devices again after a change. */
export async function refresh(): Promise<void> {
  await queryClient.invalidateQueries({ queryKey: keys.users });
}

/** A link of the API: without `public_url` it is a path alone, which the address of the app completes. */
export function absolute(link: string, origin = location.origin): string {
  return link.startsWith('/') ? origin + link : link;
}

/**
 * Tells why an action failed. The client shows a 403 already; the last enabled admin has its own
 * message; anything else gets `message`.
 */
export function failed(error: unknown, message: string): void {
  if (error instanceof ApiError && error.status === 403) return;
  toast(error instanceof ApiError && error.code === 'last_admin' ? m.users_last_admin() : message);
}

/** The colors of the initials, as in the design: one for each user, by id. */
const colors = ['#8c9bff', '#ff6a3d', '#2fd3c6', '#c6f432', '#e9c46a', '#f78154'];

export function avatarColor(id: number): string {
  return colors[Math.abs(id) % colors.length];
}
