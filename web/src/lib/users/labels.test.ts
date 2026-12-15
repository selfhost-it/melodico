import { describe, expect, it } from 'vitest';
import { setLanguagePreference } from '../i18n/locale.svelte';
import { deviceMeta, deviceWhen, userStatus } from './labels';
import type { Device, User } from './users';

const now = Date.UTC(2026, 11, 9, 12);
const s = now / 1000;
const user = { disabled: false, online: false, last_seen_at: null } as unknown as User;
const session = (change: Partial<Device>) =>
  ({
    kind: 'session',
    id: 'a',
    mobile: false,
    auth_method: 'password',
    created_at: 0,
    last_seen_at: s - 3 * 86_400,
    current: false,
    ip: '192.168.1.20',
    place: 'home',
    ...change
  }) as Device;

describe('labels of the Users page', () => {
  it('tell the state of a user', () => {
    setLanguagePreference('it');
    expect(userStatus(user, now)).toBe('Mai connesso');
    expect(userStatus({ ...user, online: true }, now)).toBe('Connesso ora');
    expect(userStatus({ ...user, last_seen_at: s - 2 * 86_400 }, now)).toBe(
      'Ultimo accesso 2 giorni fa'
    );
    expect(userStatus({ ...user, online: true, disabled: true }, now)).toBe('Disattivato');
  });

  it('tell where a device is and when it was used', () => {
    setLanguagePreference('it');
    expect(deviceMeta(session({}))).toBe('Rete di casa · 192.168.1.20');
    expect(deviceMeta(session({ place: 'away' }))).toBe('Fuori casa');
    expect(deviceMeta(session({ current: true, place: 'away' }))).toBe(
      'Questo dispositivo · 192.168.1.20'
    );
    const key = {
      ...session({ place: 'away' }),
      kind: 'app_key',
      id: 3,
      device: 'Symfonium'
    } as Device;
    expect(deviceMeta(key)).toBe('API Subsonic · fuori casa');
    expect(deviceWhen(session({}), now)).toBe('3 giorni fa');
    expect(deviceWhen(session({ last_seen_at: s - 60 }), now)).toBe('Ora');
    expect(deviceWhen({ ...key, last_seen_at: null } as Device, now)).toBe('Mai usata');
  });
});
