use super::{
    Access, Libraries, Library, Overrides, Permission, Permissions, Quality, Rights, Role,
    effective_permissions,
};
use Permission::{AppAccess, DownloadOriginals, SharePlaylists, StartScan, UseAi};

const ROLES: [Role; 3] = [Role::Admin, Role::User, Role::Listener];

/// The permissions of the role, as docs/permissions.md lists them.
fn expected_default(role: Role, permission: Permission) -> bool {
    match role {
        Role::Admin => true,
        Role::User => matches!(permission, DownloadOriginals | SharePlaylists | AppAccess),
        Role::Listener => permission == AppAccess,
    }
}

#[test]
fn each_role_has_its_default_permissions() {
    for role in ROLES {
        let set = effective_permissions(role, &Overrides::new());
        assert_eq!(set, role.defaults(), "{role:?}");
        for permission in Permission::ALL {
            assert_eq!(
                set.contains(permission),
                expected_default(role, permission),
                "{role:?} {permission:?}"
            );
        }
    }
}

#[test]
fn scans_and_ai_are_for_admins_by_default() {
    for permission in [StartScan, UseAi] {
        let admins: Vec<Role> = ROLES
            .into_iter()
            .filter(|role| role.defaults().contains(permission))
            .collect();
        assert_eq!(admins, [Role::Admin], "{permission:?}");
    }
}

#[test]
fn an_override_adds_or_takes_away_each_permission_but_not_from_an_admin() {
    for role in ROLES {
        for permission in Permission::ALL {
            for on in [true, false] {
                let overrides = Overrides::from([(permission, on)]);
                let set = effective_permissions(role, &overrides);
                let expected = role == Role::Admin || on;
                assert_eq!(
                    set.contains(permission),
                    expected,
                    "{role:?} {permission:?} {on}"
                );
                for other in Permission::ALL.into_iter().filter(|p| *p != permission) {
                    assert_eq!(
                        set.contains(other),
                        expected_default(role, other),
                        "{role:?} {permission:?} {on}: {other:?} is untouched"
                    );
                }
            }
        }
    }
}

#[test]
fn only_a_listener_cannot_contribute() {
    assert!(Role::Admin.contributes());
    assert!(Role::User.contributes());
    assert!(!Role::Listener.contributes());
    // Not even with every permission.
    let all = Overrides::from(Permission::ALL.map(|p| (p, true)));
    assert_eq!(
        effective_permissions(Role::Listener, &all),
        Permissions::ALL
    );
    assert!(!Role::Listener.contributes());
}

#[test]
fn names_round_trip() {
    for role in ROLES {
        assert_eq!(Role::parse(role.as_str()), Some(role));
    }
    assert_eq!(Role::parse("owner"), None);
    let overrides: Overrides =
        serde_json::from_str(r#"{"use_ai": true, "download_originals": false}"#).unwrap();
    assert_eq!(
        overrides,
        Overrides::from([(UseAi, true), (DownloadOriginals, false)])
    );
    for permission in Permission::ALL {
        let json = serde_json::to_string(&Overrides::from([(permission, true)])).unwrap();
        assert_eq!(json, format!(r#"{{"{}":true}}"#, permission.as_str()));
    }
    assert!(serde_json::from_str::<Overrides>(r#"{"fly": true}"#).is_err());
    assert!(serde_json::from_str::<Overrides>(r#"{"use_ai": 1}"#).is_err());
    let set = Permissions::of(&[UseAi, AppAccess]);
    assert_eq!(set.iter().collect::<Vec<_>>(), [AppAccess, UseAi]);
}

#[test]
fn the_columns_of_a_user_give_its_access() {
    let libraries = Libraries {
        radio: false,
        ..Libraries::ALL
    };
    let access = Access::from_columns("user", r#"{"use_ai": true}"#, libraries, "320").unwrap();
    assert_eq!(access.role, Role::User);
    assert_eq!(access.max_quality, Quality::Kbps320);
    assert!(access.permissions.contains(UseAi));
    assert!(access.permissions.contains(DownloadOriginals));
    assert_eq!(
        access.libraries.iter().collect::<Vec<_>>(),
        [Library::Music, Library::Audiobooks]
    );
    assert!(!access.libraries.contains(Library::Radio));
    assert!(Access::from_columns("owner", "{}", libraries, "320").is_err());
    assert!(Access::from_columns("user", r#"{"fly": true}"#, libraries, "320").is_err());
    assert!(Access::from_columns("user", "{}", libraries, "256").is_err());
}

#[test]
fn each_quality_has_its_name() {
    for quality in [Quality::Original, Quality::Kbps320, Quality::Kbps128] {
        assert_eq!(Quality::parse(quality.as_str()), Some(quality));
        let json = serde_json::to_string(&quality).unwrap();
        assert_eq!(json, format!("\"{}\"", quality.as_str()));
    }
    assert_eq!(Quality::parse("256"), None);
}

#[test]
fn rights_refuse_any_unknown_key_or_value() {
    let json = r#"{"role": "listener", "overrides": {"use_ai": true},
        "libraries": {"music": true, "audiobooks": false, "radio": true}, "max_quality": "128"}"#;
    let rights: Rights = serde_json::from_str(json).unwrap();
    assert_eq!(
        rights,
        Rights {
            role: Role::Listener,
            overrides: Overrides::from([(UseAi, true)]),
            libraries: Libraries {
                audiobooks: false,
                ..Libraries::ALL
            },
            max_quality: Quality::Kbps128,
        }
    );
    for wrong in [
        json.replace("\"128\"", "\"256\""),
        json.replace("listener", "owner"),
        json.replace("use_ai", "fly"),
        json.replace("\"radio\"", "\"podcasts\""),
        json.replace("\"radio\": true", "\"radio\": 1"),
        json.replace("\"max_quality\"", "\"theme\": \"dark\", \"max_quality\""),
        json.replace(", \"radio\": true", ""),
    ] {
        assert!(serde_json::from_str::<Rights>(&wrong).is_err(), "{wrong}");
    }
}

#[test]
fn a_quality_is_one_of_three_strings_and_anything_else_a_wrong_value() {
    let read = serde_json::from_str::<Quality>;
    assert_eq!(read(r#""original""#).unwrap(), Quality::Original);
    assert_eq!(read(r#""320""#).unwrap(), Quality::Kbps320);
    assert_eq!(read(r#""128""#).unwrap(), Quality::Kbps128);
    for wrong in ["320", r#""256""#, "null", "true"] {
        let error = read(wrong).unwrap_err();
        // A data error, not a syntax error: axum answers 422, not 400.
        assert!(error.is_data(), "{wrong}: {error}");
        assert!(
            error.to_string().contains(r#""original", "320", "128""#),
            "{wrong}: {error}"
        );
    }
    assert_eq!(
        serde_json::to_string(&Quality::Kbps320).unwrap(),
        r#""320""#
    );
}

#[test]
fn legacy_metadata_overrides_are_only_accepted_in_storage() {
    for old in [true, false] {
        let json = format!(r#"{{"edit_metadata":{old},"start_scan":true,"app_access":false}}"#);
        assert!(serde_json::from_str::<Overrides>(&json).is_err());
        for role in ROLES {
            let rights = Rights::from_columns(role.as_str(), &json, Libraries::ALL, "128").unwrap();
            assert_eq!(
                rights.overrides,
                Overrides::from([(StartScan, true), (AppAccess, false)])
            );
            let permissions = rights.access().permissions;
            assert_eq!(rights.role, role);
            assert!(permissions.contains(StartScan));
            assert_eq!(permissions.contains(AppAccess), role == Role::Admin);
        }
    }
    for bad in [
        r#"{"edit_metadata":1}"#,
        r#"{"edit_metadata":true,"extra":false}"#,
    ] {
        assert!(Rights::from_columns("user", bad, Libraries::ALL, "128").is_err());
    }
}
