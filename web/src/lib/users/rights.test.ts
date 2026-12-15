import { describe, expect, it } from 'vitest';
import {
  customized,
  newRights,
  overridesOf,
  patchOf,
  permissionsOf,
  rightsOf,
  sameRights,
  withPermission,
  withRole
} from './rights';

const libraries = { music: true, audiobooks: false, radio: true };
const user = rightsOf({ role: 'user', overrides: {}, libraries, max_quality: '320' });

describe('rights', () => {
  it('give the permissions of the role with the overrides, all of them to an admin', () => {
    expect(permissionsOf('user', { use_ai: true, download_originals: false })).toEqual([
      'share_playlists',
      'app_access',
      'use_ai'
    ]);
    expect(permissionsOf('listener', {})).toEqual(['app_access']);
    expect(permissionsOf('admin', { use_ai: false })).toHaveLength(6);
  });

  it('turn the permissions back into overrides', () => {
    const custom = withPermission(withPermission(user, 'edit_metadata', true), 'app_access', false);
    expect(custom.permissions).toEqual(['download_originals', 'edit_metadata', 'share_playlists']);
    expect(overridesOf(custom)).toEqual({ edit_metadata: true, app_access: false });
    expect(customized(custom)).toBe(true);
    expect(customized(user)).toBe(false);
    expect(overridesOf(withRole(custom, 'admin'))).toEqual({});
  });

  it('take the permissions of a new role', () => {
    const listener = withRole(withPermission(user, 'use_ai', true), 'listener');
    expect(listener.permissions).toEqual(['app_access']);
    expect(customized(listener)).toBe(false);
    expect(newRights().permissions).toEqual([
      'download_originals',
      'share_playlists',
      'app_access'
    ]);
  });

  it('patch only what changed', () => {
    expect(patchOf(user, user)).toEqual({});
    expect(sameRights(user, { ...user, libraries: { ...libraries } })).toBe(true);
    const draft = { ...withPermission(user, 'use_ai', true), max_quality: 'original' as const };
    expect(patchOf(user, draft)).toEqual({ overrides: { use_ai: true }, max_quality: 'original' });
    expect(patchOf(user, withRole(user, 'listener'))).toEqual({ role: 'listener', overrides: {} });
    const radioOff = { ...user, libraries: { ...libraries, radio: false } };
    expect(sameRights(user, radioOff)).toBe(false);
    expect(patchOf(user, radioOff)).toEqual({
      libraries: { music: true, audiobooks: false, radio: false }
    });
  });
});
