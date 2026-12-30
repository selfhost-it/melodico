//! What a user may do and see: a role, five permissions with the overrides of the user, the
//! libraries of the user and the maximum quality of streaming. See docs/permissions.md.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// The role of a user.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// Manages users, libraries and the server; has every permission.
    Admin,
    /// Listens, votes, creates playlists and favorites.
    User,
    /// Listens only: no votes, playlists or favorites.
    Listener,
}

impl Role {
    /// The name in the database and in the API.
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Admin => "admin",
            Role::User => "user",
            Role::Listener => "listener",
        }
    }

    /// The role named `name`, if any.
    pub fn parse(name: &str) -> Option<Role> {
        [Role::Admin, Role::User, Role::Listener]
            .into_iter()
            .find(|role| role.as_str() == name)
    }

    /// The permissions of the role, before the overrides of the user.
    pub fn defaults(self) -> Permissions {
        use Permission::{AppAccess, DownloadOriginals, SharePlaylists};
        match self {
            Role::Admin => Permissions::ALL,
            Role::User => Permissions::of(&[DownloadOriginals, SharePlaylists, AppAccess]),
            Role::Listener => Permissions::of(&[AppAccess]),
        }
    }

    /// True if the user may vote, add favorites, create playlists and disable tracks: everyone but a
    /// listener, whatever its overrides.
    pub fn contributes(self) -> bool {
        self != Role::Listener
    }
}

/// A permission that the role gives and an override of the user can add or take away.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Permission {
    /// Download the original files.
    DownloadOriginals,
    /// Share playlists.
    SharePlaylists,
    /// Start a scan of the library.
    StartScan,
    /// Use the apps: the Subsonic API.
    AppAccess,
    /// Use the AI features.
    UseAi,
}

impl Permission {
    /// Every permission, in the order of the Users page.
    pub const ALL: [Permission; 5] = [
        Permission::DownloadOriginals,
        Permission::SharePlaylists,
        Permission::StartScan,
        Permission::AppAccess,
        Permission::UseAi,
    ];

    /// The name in the database and in the API.
    pub fn as_str(self) -> &'static str {
        match self {
            Permission::DownloadOriginals => "download_originals",
            Permission::SharePlaylists => "share_playlists",
            Permission::StartScan => "start_scan",
            Permission::AppAccess => "app_access",
            Permission::UseAi => "use_ai",
        }
    }

    const fn bit(self) -> u8 {
        1 << self as u8
    }
}

/// A set of permissions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Permissions(u8);

impl Permissions {
    pub const NONE: Permissions = Permissions(0);
    pub const ALL: Permissions = Permissions::of(&Permission::ALL);

    /// The set of `list`.
    pub const fn of(list: &[Permission]) -> Permissions {
        let mut bits = 0;
        let mut i = 0;
        while i < list.len() {
            bits |= list[i].bit();
            i += 1;
        }
        Permissions(bits)
    }

    pub fn contains(self, permission: Permission) -> bool {
        self.0 & permission.bit() != 0
    }

    /// This set with `permission` added, or taken away if `on` is false.
    #[must_use]
    pub fn with(self, permission: Permission, on: bool) -> Permissions {
        if on {
            Permissions(self.0 | permission.bit())
        } else {
            Permissions(self.0 & !permission.bit())
        }
    }

    /// The permissions of the set, in the order of [`Permission::ALL`].
    pub fn iter(self) -> impl Iterator<Item = Permission> {
        Permission::ALL
            .into_iter()
            .filter(move |p| self.contains(*p))
    }
}

/// The permissions of a user that differ from those of the role: `{"use_ai": true}` as JSON, in the
/// `perm_overrides` column.
pub type Overrides = BTreeMap<Permission, bool>;

/// The permissions of a user with `role` and `overrides`: an admin has all of them and its
/// overrides count for nothing.
pub fn effective_permissions(role: Role, overrides: &Overrides) -> Permissions {
    if role == Role::Admin {
        return Permissions::ALL;
    }
    overrides
        .iter()
        .fold(role.defaults(), |set, (&permission, &on)| {
            set.with(permission, on)
        })
}

/// A library that each user may see or not.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Library {
    Music,
    Audiobooks,
    Radio,
}

impl Library {
    pub const ALL: [Library; 3] = [Library::Music, Library::Audiobooks, Library::Radio];

    /// The name in the API.
    pub fn as_str(self) -> &'static str {
        match self {
            Library::Music => "music",
            Library::Audiobooks => "audiobooks",
            Library::Radio => "radio",
        }
    }
}

/// The libraries of a user: the columns `lib_music`, `lib_audiobooks` and `lib_radio`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Libraries {
    pub music: bool,
    pub audiobooks: bool,
    pub radio: bool,
}

impl Libraries {
    pub const ALL: Libraries = Libraries {
        music: true,
        audiobooks: true,
        radio: true,
    };

    pub fn contains(self, library: Library) -> bool {
        match library {
            Library::Music => self.music,
            Library::Audiobooks => self.audiobooks,
            Library::Radio => self.radio,
        }
    }

    /// The libraries of the set, in the order of [`Library::ALL`].
    pub fn iter(self) -> impl Iterator<Item = Library> {
        Library::ALL
            .into_iter()
            .filter(move |library| self.contains(*library))
    }
}

/// The highest quality a user may stream, the column `max_quality`; streaming never goes above it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[schema(as = MaxQuality)]
pub enum Quality {
    /// The original file.
    #[serde(rename = "original")]
    Original,
    #[serde(rename = "320")]
    Kbps320,
    #[serde(rename = "128")]
    Kbps128,
}

impl Quality {
    /// The name in the database and in the API.
    pub fn as_str(self) -> &'static str {
        match self {
            Quality::Original => "original",
            Quality::Kbps320 => "320",
            Quality::Kbps128 => "128",
        }
    }

    /// The quality named `name`, if any.
    pub fn parse(name: &str) -> Option<Quality> {
        [Quality::Original, Quality::Kbps320, Quality::Kbps128]
            .into_iter()
            .find(|quality| quality.as_str() == name)
    }
}

/// A name of [`Quality::as_str`]. Anything else, the number 320 too, is a wrong value of the right
/// syntax: the API answers 422 `invalid_request` naming the three strings, not 400 "invalid JSON".
impl<'de> Deserialize<'de> for Quality {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Name;
        impl serde::de::Visitor<'_> for Name {
            type Value = Quality;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str(r#"one of the strings "original", "320", "128""#)
            }
            fn visit_str<E: serde::de::Error>(self, name: &str) -> Result<Quality, E> {
                Quality::parse(name)
                    .ok_or_else(|| E::invalid_value(serde::de::Unexpected::Str(name), &self))
            }
        }
        deserializer.deserialize_str(Name)
    }
}

/// What a user may do and see. The server reads it with the session at each request, so a change
/// applies at the next request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Access {
    pub role: Role,
    /// The permissions of the role with the overrides of the user.
    pub permissions: Permissions,
    pub libraries: Libraries,
    pub max_quality: Quality,
}

impl Access {
    /// The access of the columns `role`, `perm_overrides` and `max_quality` of a user, with its
    /// libraries. An unknown value is an error, never a fallback to other rights.
    pub fn from_columns(
        role: &str,
        overrides: &str,
        libraries: Libraries,
        max_quality: &str,
    ) -> Result<Access, String> {
        Rights::from_columns(role, overrides, libraries, max_quality).map(|rights| rights.access())
    }
}

/// What an admin sets for a user: as JSON, `{"role": "user", "overrides": {"use_ai":
/// true}, "libraries": {"music": true, "audiobooks": true, "radio": false}, "max_quality": "320"}`.
/// Any other key or value is refused.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rights {
    pub role: Role,
    pub overrides: Overrides,
    pub libraries: Libraries,
    pub max_quality: Quality,
}

impl Rights {
    /// The rights of the columns `role`, `perm_overrides` and `max_quality` of a user, with its
    /// libraries. An unknown value is an error, never a fallback to other rights.
    pub fn from_columns(
        role: &str,
        overrides: &str,
        libraries: Libraries,
        max_quality: &str,
    ) -> Result<Rights, String> {
        // Old databases and restored snapshots may still contain this boolean.
        // Accept it only at the storage boundary, never as a new delegation.
        #[derive(Deserialize)]
        struct StoredOverrides {
            #[serde(default, rename = "edit_metadata")]
            _legacy_edit_metadata: bool,
            #[serde(flatten)]
            permissions: Overrides,
        }
        let role = Role::parse(role).ok_or_else(|| format!("unknown role {role:?}"))?;
        let overrides: StoredOverrides = serde_json::from_str(overrides)
            .map_err(|e| format!("invalid permission overrides: {e}"))?;
        let max_quality = Quality::parse(max_quality)
            .ok_or_else(|| format!("unknown maximum quality {max_quality:?}"))?;
        Ok(Rights {
            role,
            overrides: overrides.permissions,
            libraries,
            max_quality,
        })
    }

    /// What the user may do and see with these rights.
    pub fn access(&self) -> Access {
        Access {
            role: self.role,
            permissions: effective_permissions(self.role, &self.overrides),
            libraries: self.libraries,
            max_quality: self.max_quality,
        }
    }
}

#[cfg(test)]
mod tests;
