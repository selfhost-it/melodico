//! Who makes a request, and what a route requires of the user. See docs/permissions.md.

use std::future::ready;

use axum::extract::{FromRequestParts, Request, State};
use axum::http::StatusCode;
use axum::http::request::Parts;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use melodico_core::access::{Access, Library, Permission, Role};

use crate::error::ApiError;

/// The signed-in user of a request, with what the user may do and see as the database says at this
/// request: a change of role, permissions or libraries applies at the next request. The session
/// middleware (`crate::session`) puts it in the request extensions; without it, a handler that takes
/// a `CurrentUser` answers 401.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CurrentUser {
    pub user_id: i64,
    pub access: Access,
}

impl CurrentUser {
    pub fn is_admin(&self) -> bool {
        self.access.role == Role::Admin
    }
}

impl<S: Send + Sync> FromRequestParts<S> for CurrentUser {
    type Rejection = ApiError;

    fn from_request_parts(
        parts: &mut Parts,
        _: &S,
    ) -> impl Future<Output = Result<Self, Self::Rejection>> + Send {
        ready(
            parts
                .extensions
                .get::<CurrentUser>()
                .copied()
                .ok_or_else(unauthorized),
        )
    }
}

/// A signed-in admin: a handler that takes it answers 401 without a user and 403 `forbidden` to a
/// user who is not an admin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RequireAdmin(pub CurrentUser);

impl<S: Send + Sync> FromRequestParts<S> for RequireAdmin {
    type Rejection = ApiError;

    fn from_request_parts(
        parts: &mut Parts,
        _: &S,
    ) -> impl Future<Output = Result<Self, Self::Rejection>> + Send {
        let user = parts.extensions.get::<CurrentUser>().copied();
        ready(
            Requirement::Admin
                .check(user.as_ref())
                .and_then(|()| user.map(RequireAdmin).ok_or_else(unauthorized)),
        )
    }
}

/// What a route requires of the user of a request. Each route of the API declares one in
/// `crate::routes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Requirement {
    /// Anyone, signed in or not.
    Public,
    /// A signed-in user.
    SignedIn,
    /// An admin.
    Admin,
    /// An admin with the library enabled.
    AdminIn(Library),
    /// A user with the permission.
    Permission(Permission),
    /// A user with the library.
    Library(Library),
    /// A user who may vote, add favorites, create playlists and disable tracks: not a listener.
    Contributor,
    /// A contributor with the library: to change what the user keeps in it.
    ContributorIn(Library),
    /// A user with the library and the permission: to take something out of the library.
    PermissionIn(Permission, Library),
}

/// A user with `permission`.
pub fn require(permission: Permission) -> Requirement {
    Requirement::Permission(permission)
}

/// A user with `library`.
pub fn require_library(library: Library) -> Requirement {
    Requirement::Library(library)
}

/// A user with `library` and `permission`.
pub fn require_in(permission: Permission, library: Library) -> Requirement {
    Requirement::PermissionIn(permission, library)
}

/// A contributor with `library`.
pub fn contribute_in(library: Library) -> Requirement {
    Requirement::ContributorIn(library)
}

impl Requirement {
    /// Ok if `user` meets the requirement. Else 401 `unauthorized` without a user, or 403 with a
    /// stable code: `forbidden` (not an admin), `forbidden_permission`, `forbidden_library` or
    /// `listener_readonly`.
    pub fn check(self, user: Option<&CurrentUser>) -> Result<(), ApiError> {
        let user = match (self, user) {
            (Requirement::Public, _) => return Ok(()),
            (_, None) => return Err(unauthorized()),
            (_, Some(user)) => user,
        };
        let access = &user.access;
        match self {
            Requirement::Library(l)
            | Requirement::AdminIn(l)
            | Requirement::ContributorIn(l)
            | Requirement::PermissionIn(_, l)
                if !access.libraries.contains(l) =>
            {
                Err(forbidden(
                    "forbidden_library",
                    format!("the library {} is not enabled for this user", l.as_str()),
                ))
            }
            Requirement::Admin | Requirement::AdminIn(_) if user.is_admin() => Ok(()),
            Requirement::Admin | Requirement::AdminIn(_) => {
                Err(forbidden("forbidden", "only an admin can do this".into()))
            }
            Requirement::Permission(p) | Requirement::PermissionIn(p, _)
                if access.permissions.contains(p) =>
            {
                Ok(())
            }
            Requirement::Permission(p) | Requirement::PermissionIn(p, _) => Err(forbidden(
                "forbidden_permission",
                format!("this needs the permission {}", p.as_str()),
            )),
            Requirement::Public | Requirement::SignedIn | Requirement::Library(_) => Ok(()),
            Requirement::Contributor | Requirement::ContributorIn(_)
                if access.role.contributes() =>
            {
                Ok(())
            }
            Requirement::Contributor | Requirement::ContributorIn(_) => Err(forbidden(
                "listener_readonly",
                "a listen-only user cannot change anything".into(),
            )),
        }
    }
}

/// Middleware of a route: the request goes on only if its user meets `requirement`.
pub(crate) async fn guard(
    State(requirement): State<Requirement>,
    request: Request,
    next: Next,
) -> Response {
    match requirement.check(request.extensions().get::<CurrentUser>()) {
        Ok(()) => next.run(request).await,
        Err(error) => error.into_response(),
    }
}

pub(crate) fn unauthorized() -> ApiError {
    ApiError::new(StatusCode::UNAUTHORIZED, "unauthorized", "sign in first")
}

fn forbidden(code: &'static str, message: String) -> ApiError {
    ApiError::new(StatusCode::FORBIDDEN, code, message)
}

#[cfg(test)]
mod tests;
