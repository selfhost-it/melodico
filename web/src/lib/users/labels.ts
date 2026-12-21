import { formatRelative } from '../i18n/format';
import { m } from '../paraglide/messages';
import { getLocale } from '../paraglide/runtime';
import type { Permission, Quality, Role } from './rights';
import type { Device, User } from './users';

// The texts of the Users page that depend on the data: roles, permissions, states, devices.

export const roleLabels: Record<Role, () => string> = {
  admin: m.role_admin,
  user: m.role_user,
  listener: m.role_listener
};

export const roleDescriptions: Record<Role, () => string> = {
  admin: m.role_admin_description,
  user: m.role_user_description,
  listener: m.role_listener_description
};

/** The name and the description of each permission. */
export const permissionLabels: Record<Permission, [() => string, () => string]> = {
  download_originals: [m.perm_download_originals, m.perm_download_originals_description],
  edit_metadata: [m.perm_edit_metadata, m.perm_edit_metadata_description],
  share_playlists: [m.perm_share_playlists, m.perm_share_playlists_description],
  start_scan: [m.perm_start_scan, m.perm_start_scan_description],
  app_access: [m.perm_app_access, m.perm_app_access_description],
  use_ai: [m.perm_use_ai, m.perm_use_ai_description]
};

export const qualityLabels: Record<Quality, () => string> = {
  original: m.quality_original,
  '320': m.quality_320,
  '128': m.quality_128
};

/** Seen this recently, in seconds, a device is "Ora": the window of `online` on the server. */
const NOW_S = 5 * 60;

const ago = (seconds: number, now: number) =>
  formatRelative(new Date(seconds * 1000), new Date(now));

/** The state of a user in the list: disabled, connected, last seen or never. */
export function userStatus(user: User, now = Date.now()): string {
  if (user.disabled) return m.users_status_disabled();
  if (user.online) return m.users_status_online();
  if (!user.last_seen_at) return m.users_status_never();
  return m.users_status_seen({ when: ago(user.last_seen_at, now) });
}

/** The day a user joined: "3 gennaio 2025". */
export function longDate(seconds: number): string {
  return new Intl.DateTimeFormat(getLocale(), {
    day: 'numeric',
    month: 'long',
    year: 'numeric'
  }).format(new Date(seconds * 1000));
}

/** Where a device is: "Questo dispositivo · IP", "Rete di casa · IP", "Fuori casa", "API Subsonic · …". */
export function deviceMeta(device: Device): string {
  if (device.kind === 'app_key') {
    if (device.place === 'home') return m.users_device_app_home();
    return device.place === 'away' ? m.users_device_app_away() : m.users_device_app();
  }
  if (device.place === 'away' && !device.current) return m.session_away();
  const where = device.current ? m.session_this() : device.place === 'home' ? m.session_home() : '';
  return [where, device.ip ?? ''].filter(Boolean).join(' · ');
}

/** The last activity of a device: "Ora", "2 giorni fa", or a key never used. */
export function deviceWhen(device: Device, now = Date.now()): string {
  if (!device.last_seen_at) return m.users_device_never();
  if (device.current || now / 1000 - device.last_seen_at < NOW_S) return m.session_now();
  return ago(device.last_seen_at, now);
}

export function matchesUser(user: User, search: string): boolean {
  const needle = search.trim().toLocaleLowerCase();
  return [user.display_name, user.username, user.email ?? ''].some((text) =>
    text.toLocaleLowerCase().includes(needle)
  );
}

export function signInLabel(user: User, configured: boolean): string {
  if (user.oidc && !user.local_password) return m.users_oidc_only();
  return user.oidc && configured ? m.users_oidc_both() : m.login_password();
}

export function oidcState(user: User, configured: boolean) {
  if (!configured) return 'off';
  if (user.oidc) return 'linked';
  return user.email ? 'pending' : 'missing';
}
