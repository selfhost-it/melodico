import type { components } from '../api/schema';

// The rights of a user as the Users page edits them (docs/permissions.md): the role,
// the permissions it ends up with, the libraries and the maximum quality.

export type Role = components['schemas']['Role'];
export type Permission = components['schemas']['Permission'];
export type Quality = components['schemas']['MaxQuality'];
export type Libraries = components['schemas']['Libraries'];
export type Overrides = Partial<Record<Permission, boolean>>;
export type RightsPatch = components['schemas']['RightsPatch'];

export const roles: Role[] = ['admin', 'user', 'listener'];
export const permissions: Permission[] = [
  'download_originals',
  'edit_metadata',
  'share_playlists',
  'start_scan',
  'app_access',
  'use_ai'
];
export const qualities: Quality[] = ['original', '320', '128'];
export const libraryKinds: (keyof Libraries)[] = ['music', 'audiobooks', 'radio'];

/** The permissions each role gives: the table of docs/permissions.md. */
export const roleDefaults: Record<Role, Permission[]> = {
  admin: permissions,
  user: ['download_originals', 'share_playlists', 'app_access'],
  listener: ['app_access']
};

export type Rights = {
  role: Role;
  /** In the order of `permissions`. */
  permissions: Permission[];
  libraries: Libraries;
  max_quality: Quality;
};

/** The permissions of `role` with `overrides`; an admin has them all. */
export function permissionsOf(role: Role, overrides: Overrides): Permission[] {
  if (role === 'admin') return [...permissions];
  return permissions.filter((p) => overrides[p] ?? roleDefaults[role].includes(p));
}

/** The rights of a user, as the API gives them. */
export function rightsOf(source: {
  role: Role;
  overrides: Overrides;
  libraries: Libraries;
  max_quality: Quality;
}): Rights {
  const { role, overrides, libraries, max_quality } = source;
  return {
    role,
    permissions: permissionsOf(role, overrides),
    libraries: { ...libraries },
    max_quality
  };
}

/** The rights of a new user: role user, every library, the original quality. */
export function newRights(role: Role = 'user'): Rights {
  return withRole(
    {
      role,
      permissions: [],
      libraries: { music: true, audiobooks: true, radio: true },
      max_quality: 'original'
    },
    role
  );
}

/** The overrides that `rights` need: the permissions that differ from those of the role. */
export function overridesOf(rights: Rights): Overrides {
  if (rights.role === 'admin') return {};
  const base = roleDefaults[rights.role];
  return Object.fromEntries(
    permissions
      .filter((p) => base.includes(p) !== rights.permissions.includes(p))
      .map((p) => [p, rights.permissions.includes(p)])
  );
}

/** Whether the permissions differ from those of the role ("Personalizzati rispetto al ruolo"). */
export function customized(rights: Rights): boolean {
  return Object.keys(overridesOf(rights)).length > 0;
}

/** Another role, with the permissions it gives. */
export function withRole(rights: Rights, role: Role): Rights {
  return { ...rights, role, permissions: [...roleDefaults[role]] };
}

/** `permission` on or off. */
export function withPermission(rights: Rights, permission: Permission, on: boolean): Rights {
  const set = new Set(rights.permissions);
  if (on) set.add(permission);
  else set.delete(permission);
  return { ...rights, permissions: permissions.filter((p) => set.has(p)) };
}

const key = (r: Rights) =>
  JSON.stringify([r.role, overridesOf(r), libraryKinds.map((k) => r.libraries[k]), r.max_quality]);

/** Whether two sets of rights give the same: the draft has nothing to save. */
export function sameRights(a: Rights, b: Rights): boolean {
  return key(a) === key(b);
}

/**
 * The body of PATCH /api/admin/users/{id} from `saved` to `draft`: only what changed, so a concurrent
 * change of another field is not undone (docs/auth.md, "Users").
 */
export function patchOf(saved: Rights, draft: Rights): RightsPatch {
  const patch: RightsPatch = {};
  if (draft.role !== saved.role) patch.role = draft.role;
  const overrides = overridesOf(draft);
  if (patch.role || JSON.stringify(overrides) !== JSON.stringify(overridesOf(saved))) {
    patch.overrides = overrides;
  }
  if (libraryKinds.some((k) => draft.libraries[k] !== saved.libraries[k])) {
    patch.libraries = { ...draft.libraries };
  }
  if (draft.max_quality !== saved.max_quality) patch.max_quality = draft.max_quality;
  return patch;
}
