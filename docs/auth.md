# Sign-in and sessions

How users sign in to the web app and how their sessions work. The principles are in
[architecture.md](architecture.md), "Security model"; the tables in [database.md](database.md).

## Passwords

`melodico_core::password` hashes passwords with Argon2id and the OWASP parameters (19 MiB, 2 passes,
1 lane), stored in the PHC string with the parameters. When the parameters change, the next sign-in
replaces the hash. A new password has 10 to 128 characters and is not the username.

## API

| Request | What it does |
| --- | --- |
| `POST /api/auth/login` `{username, password, remember}` | 200 with the profile and a new session cookie; 401 `invalid_credentials` |
| `POST /api/auth/logout` | 204: ends the session of the request and removes the cookie |
| `GET /api/auth/me` | The signed-in user: `id`, `created_at` (Unix seconds), `username`, `display_name`, `email`, `role`, `permissions`, `libraries`, `max_quality` ([permissions.md](permissions.md)), `oidc` (the identity provider manages the account) and `local_password` (the user has a password of melodico); 401 `unauthorized` |

The username is matched whatever its ASCII case. An unknown user, a wrong password, a user of OIDC only
and a disabled user get the same 401 `invalid_credentials`, after the same work: without a hash to check,
the server checks a dummy one.

## The sign-in page

Before you submit the form, the sign-in page only requests `GET /api/server/info` for the
server version, the identity provider name and whether first-time setup is pending. The
password reset page checks the reset link. The browser draws the background covers from
the same shapes and colors on every server. Library artwork and metadata require a signed-in session.

## Sign-in with OIDC

With an `[oidc]` section ([configuration.md](configuration.md), "OIDC") users can sign in with a
provider such as Authentik ([deployment/authentik.md](deployment/authentik.md)). The code is in
`crates/melodico-server/src/oidc/` and `melodico_core::users::oidc`.

| Request | What it does |
| --- | --- |
| `GET /api/auth/oidc/start?remember=true&next=/artists` | 303 to the provider; `remember` is "Remember this device", `next` the page to open after the sign-in |
| `GET /api/auth/oidc/callback` | Where the provider sends the browser back: 303 to `next` (`/` without one) with a new session cookie, or to `/login?oidc_error=<code>` |
| `GET /api/server/info` | `oidc`: `{"display_name": ...}` once the provider is found, else null: the sign-in page shows the button then. Also `needs_setup` ([First start](#first-start)) and `version`, for the sign-in page. `features` is null without a session: the web app then opens the setup or the sign-in page without asking `/api/auth/me` |

Without `[oidc]` both OIDC requests are 404 `not_found`.

- **Discovery.** At start melodico reads the discovery document of `oidc.issuer_url` and the keys of the
  provider. Until that works, sign-in with OIDC is off and the log has a warning at each attempt: the
  next one comes 1 s later, then twice as late each time, 5 minutes at most. The keys are read once:
  after the provider rotates its signing key, restart melodico.
- **Start.** Authorization code flow with PKCE (S256), a random `state` and `nonce`, the scopes of
  `oidc.scopes`, and the redirect URI `{public_url}/api/auth/oidc/callback`. The state, the nonce,
  the PKCE verifier, `remember` and `next` wait in the cookie `melodico_oidc`: JSON signed with
  HMAC-SHA256 under a key made at each start of the server,
  `Path=/api/auth/oidc; HttpOnly; SameSite=Lax; Max-Age=600`, and `Secure` with an `https://`
  `public_url`. A sign-in left open over a restart starts again.
  `next` stays only when the URL parser reads it as a path of this site (not `//host`, `/\host` or
  `/<tab>/host`), else it is `/`.
- **Callback.** The `state` must match the cookie, which the callback always removes. melodico exchanges
  the code with the verifier and checks the ID token: signature, issuer, audience, expiry and nonce. When
  the token lacks `email` or `name`, melodico reads userinfo, for the same subject. `email` and
  `email_verified` always come from the same place: both from the ID token, or both from userinfo.
  When userinfo fails, the log has a warning and the ID token decides alone, with the rules of
  **Users** below: a linked subject, or a verified email in the ID token, still signs in.
- **Users.** No sign-in creates a user and there is no registration: an admin creates the account,
  with the email of the person ([Users](#users)). At each sign-in:
  1. issuer and subject (`sub`) already linked to a user: that user signs in;
  2. else, with `email_verified` true and exactly one account without a link whose email is the same
     (ASCII upper and lower case aside), the sign-in links that account (one `UPDATE` guarded by
     `oidc_subject IS NULL`, so two first sign-ins at once link it once) and signs it in. When that
     account is disabled, the sign-in is refused (`account_disabled`) and writes nothing: no link,
     no name, no email. Enabled again, the account links at its next sign-in;
  3. else the sign-in is refused (`oidc_no_account`): no email, an email not verified, no account or
     two with that email, or the account already linked to another subject. The sign-in page tells
     the person to ask the admin for an account.

  The log names each link (the id of the user) and each refusal with its reason, never a token or an
  email. A username is never matched, so the person cannot take a local user of the same name. The
  name and the email of a linked user follow the provider at each sign-in; one the provider does not
  send stays as it is (so a sign-in without an email keeps the saved one, which the admin cannot set
  for a linked account); the username stays.
- **Unlinking.** The server records when the account first links, in Unix seconds. Older links
  have no recorded date. An admin can unlink an account that has a local password. Existing
  sessions stay open. The next sign-in with the same verified email can link the account again
  under the same rules, with a new date.
- **Role.** Only an admin of melodico sets it, in Settings › Users. A sign-in never changes it, and the
  groups of the provider do not count.
- **Password.** A linked account keeps its password of melodico, and signs in with either.
- **Disabled users.** A user disabled in melodico does not sign in (`account_disabled`), and an
  account without a link is not linked while disabled.
- **Session.** As with a password, with `auth_method` `oidc` in the list of devices.

The codes of `oidc_error`: `oidc_unavailable` (the provider is not found yet), `oidc_denied` (the
provider refused, for example by its access policy), `oidc_no_account` (no account for this person,
above), `account_disabled`, `oidc_failed` (any other
failure: a wrong state, nonce, audience or signature, an expired cookie, a provider error). The details
go to the log, never the tokens.

## First start

A new server cannot be taken by someone else: the first admin needs a code that only the log shows,
or is preset with a password from the environment or a file ([configuration.md](configuration.md), "First admin").

At each start with `initial_admin`, melodico creates that admin if the username is missing.
Remove the preset after setup if you want to be able to delete that account permanently.
At start, if no admin can sign in (there is none, or every admin is disabled), melodico writes a setup
code in the log. This holds with `initial_admin` too, when its user exists but is not an admin: the
preset changes no existing user. The warning in the log:

```
    No admin yet. Setup code: K7QX-M3PA
```

- The code is `XXXX-XXXX`: 8 characters, 40 random bits, from `ABCDEFGHJKLMNPQRSTUVWXYZ23456789`
  (no 0, O, 1 or I). It is accepted in any case, with or without the dash.
- Only its SHA-256 stays in memory (`melodico_server::setup`); every start without an admin writes a new
  one.
- It works once: the setup that uses it ends it.

| Request | What it does |
| --- | --- |
| `GET /api/setup/status` | `{"needs_setup": true}` while the code waits for the first admin; once the setup is done, 409 `setup_done` |
| `POST /api/setup/check` `{code}` | Checks the code without ending it, for the first step of the setup wizard: 200 with the folders of the configuration, `{music_dir, audiobooks_dir}`, each `{path, state}` (`readable`, `empty`, `not_found`, `unreadable`) or null when it is not configured |
| `POST /api/setup/folders` `{code, root, path}` | The subfolders of a folder of the configuration, for "Browse" of the setup wizard: `root` is `music` or `audiobooks`, `path` is relative to it (empty for the folder itself). 200 with `{folders, more}`: names only, in order, 500 at most (`more` tells that there are others), never files. Read only: the folders change in the configuration |
| `POST /api/setup` `{code, username, password}` | Creates the admin, ends the code and signs the admin in, as a sign-in without "Remember this device": 200 with the profile and the session cookie |

Errors of `POST /api/setup`: 401 `invalid_setup_code`, 422 `invalid_username` (empty) or
`weak_password` (the rules of [Passwords](#passwords)), 409 `username_taken`, and 409 `setup_done`
once there is an admin or without a code. A wrong code counts towards limits like those of a sign-in,
kept apart from them: every attempt counts against the code, as if it were one username, and against
the address. A right code clears its failures, so a weak password does not count. `POST /api/setup/check`
and `POST /api/setup/folders` give the same 401 and 409 and share these limits: all three count against the
same code.

`POST /api/setup/folders` never leaves the folder of the configuration: a `path` with `..`, an absolute one
or a link to outside is 400 `invalid_path`; a folder that is not there is 404 `not_found`, one the server
cannot read 422 `folder_unreadable`.

Getting back a lost admin (every admin disabled, or a database without one) creates a new admin with
another username: the setup changes no existing user, and the username of an existing one gives 409
`username_taken`.

## New passwords

An admin creates for a user a link to choose a new password, valid for 24 hours
(`melodico_core::password_resets`, `crates/melodico-server/src/password_resets.rs`). melodico sends no
email: the admin shares the link, as they like. The database keeps only the SHA-256 of the token, 32
random bytes in base64url.

- The link is `{public_url}/reset-password/<token>`. Without `public_url` the API gives the path alone,
  `/reset-password/<token>`, and the app adds its own address.
- It works once. A new link of the same user replaces the earlier ones: they stop working.
- Once the password is set, every session of the user ends, and with them their event streams.
- A user of OIDC only (no password of melodico) gets no link: Authentik manages the account.
- The logs show `{token}` in place of the token, in the paths of the API and of the app.

| Request | What it does |
| --- | --- |
| `POST /api/admin/users/{id}/password-reset` | Admin: a new link, 201 `{link, expires_at}`; 404 `not_found` for an unknown user, 403 `managed_by_oidc` for a user of OIDC only |
| `GET /api/password-reset/{token}` | Anyone with the link: `{username, expires_at}` |
| `POST /api/password-reset/{token}` `{password}` | Sets the password and ends every session of the user: 204. 422 `weak_password` (the rules of [Passwords](#passwords)), and the link stays valid; 403 `managed_by_oidc` |

A link that does not work answers:

| Status | Code | When |
| --- | --- | --- |
| 404 | `link_not_found` | No link has this token: it never existed, or a new link replaced it |
| 410 | `link_expired` | It has expired |
| 410 | `link_used` | It worked once already |

Each such use counts towards limits like those of a sign-in, kept apart from them: against the
links from that address as if they were one username, and against the address. The failures of one
address never slow down the others: the secret of a token, 32 random bytes, is out of reach of guesses
spread over many addresses. A link that works clears the failures of the links from its address.

## Devices

The sessions of a user are the devices of the user.

| Request | What it does |
| --- | --- |
| `GET /api/me/sessions` | The devices of the signed-in user, the latest used first |
| `DELETE /api/me/sessions/{id}` | 204: ends a session of the signed-in user; 404 for a session of anyone else |
| `POST /api/me/sessions/revoke-others` | Ends every other session of the user: `{"revoked": n}` |
| `GET /api/admin/users/{id}/sessions` | Admin: the devices of the user `id`; 404 for an unknown user |
| `POST /api/admin/users/{id}/logout-all` | Admin: ends every session of the user at once: `{"revoked": n}` |
| `DELETE /api/admin/users/{id}/sessions/{session}` | Admin: 204, ends one session of the user; 404 for an unknown user or a session that is not theirs |
| `DELETE /api/admin/users/{id}/app-keys/{key}` | Admin: 204, revokes one app key of the user; 404 for an unknown user, a key that is not theirs or one already revoked |

Each device has `id`, `kind` (`session`), `device` (browser and system from the `User-Agent`, as
"Firefox · Linux", or null), `mobile` (phone or tablet), `ip`, `place` (`home` in one of
`home_networks`, else `away`), `auth_method`, `created_at` and `last_seen_at` (Unix seconds), and
`current` (the session of the request). An ended session stops working at the next request, and its
open event streams end.

The keys of the apps that are not revoked join the list with `kind` `app_key`: `id` (the id of the
key), `device` (its name), `client` (the parameter `c` of the app at its last use), `ip` and `place`
of the last use, `auth_method` `app_key`, `created_at`, `last_seen_at` (the last use, null if never
used), `mobile` and `current` false. A key never used sorts by its creation. The user revokes them
through [Keys for the apps](#keys-for-the-apps), an admin through
`DELETE /api/admin/users/{id}/app-keys/{key}`; the requests of the sessions above never end a key.

## Users

In **Settings › Users**, admins can search by name, username or email. Select **Add user** and
enter a username, an optional email and a password. The new account starts with the User role
and the server defaults. Select a card to change its role, streaming quality, libraries or
permissions. **Save** applies these changes together. **Cancel** or selecting a different
account discards the draft.

Email edits, password links and device actions take effect separately. For a linked account
with a local password, **Unlink** removes the Authentik link immediately. It leaves sessions
open and allows a new link at the next sign-in with the same verified email. See
[Sign-in with OIDC](#sign-in-with-oidc). The Authentik section shows the connection status
and opens the configuration guide.

The implementation is in `melodico_core::users::admin` and
`crates/melodico-server/src/users.rs`. Every request is for admins only: 401 without a user, 403
`forbidden` for anyone else.

| Request | What it does |
| --- | --- |
| `GET /api/admin/users` | Every user, by display name; `libraries`: `{tracks, audiobooks, stations}`, what each library holds; `playing`: the tracks of `now_playing`, as in the track lists |
| `POST /api/admin/users` `{username, password, email?, role, overrides?, libraries?, max_quality?}` | 201 `{id}`: a new user with a password of melodico, its display name the username, no OIDC link; no session opens. The admin tells the user the password, and the user changes it in Settings › Preferences. The rights default to no override, every library, `original`. The username is trimmed: 422 `invalid_username` when empty; 422 `weak_password` ([Passwords](#passwords)); 422 `invalid_request` for an email not valid, with the rule of `PUT /api/me/profile` (empty: no email); 409 `username_taken`, with other upper and lower case letters too and for two requests at once (the unique index decides). The log names the admin, the id and the role of the new user, never the password |
| `PATCH /api/admin/users/{id}` `{role?, overrides?, libraries?, max_quality?}` | 204: changes the rights given, the rest stays; `overrides` replaces every override. The statement writes only the columns given, so a concurrent change of another one is not undone. They apply at the next request of the user ([permissions.md](permissions.md)) |
| `PUT /api/admin/users/{id}/email` `{email}` | 204: sets or corrects the email of the user, with the rule of `PUT /api/me/profile` (null or empty: no email; 422 `invalid_request` when not valid). The first sign-in with Authentik links the account by this email: so a user created without an email, or with a wrong one, gets the right one. 403 `managed_by_oidc` for a user linked already: the provider sets its email at each sign-in |
| `DELETE /api/admin/users/{id}/oidc` | 204 even if already unlinked. Clears the issuer, subject and link date. 409 `no_local_password` if the account has no password of melodico, 404 `not_found` for an unknown user |
| `POST /api/admin/users/{id}/disable` | 204: the user can no longer sign in; its sessions end, its app keys stop working |
| `POST /api/admin/users/{id}/enable` | 204: the user can sign in again; its app keys work again |
| `DELETE /api/admin/users/{id}` | 204: deletes the user with its sessions, app keys, ratings, favorites, plays, queue, playlists, personal stations and radio history. Its stations go with their favorites and history, published ones too ([radio.md](radio.md)). Its shared playlists go for everyone: the page asks for a confirmation and says so first (`shared_playlists`). The server also clears the user’s now-playing entries |

Each user has `id`, `username`, `display_name`, `email` (null: "nessuna email"), `role`, `overrides`,
`permissions` (those of the role with the overrides), `libraries`, `max_quality`, `disabled`, `oidc`
(linked to Authentik), `oidc_linked_at` (Unix seconds, null for older or absent links),
`local_password` (has a password of melodico: the admin can send a link for a
new one), `created_at`, `last_seen_at` (the last use of a session or an app key, null if never), `online` (seen in
the last 5 minutes, or playing), `plays`, `shared_playlists` and `now_playing` (what the user plays on
each device; `nowplaying.changed` brings the changes). The devices, the logout from every device and the
links for a new password are in [Devices](#devices) and [New passwords](#new-passwords).

The server never stays without an enabled admin: the last one keeps the role, stays enabled and is not
deleted, 409 `last_admin`. The statement that writes checks it, so two admins that demote each other at
once cannot both succeed. An admin does not change their own role, disable or delete their own account:
409 `own_account`. An unknown user is 404 `not_found`; an unknown key or value in the body, 422.

## Keys for the apps

The Subsonic apps (Substreamer, Symfonium, Feishin) never get the account password.
A user with the permission `app_access` creates a
key for each device (`melodico_core::app_keys`, `crates/melodico-server/src/app_keys.rs`):

| Request | What it does |
| --- | --- |
| `GET /api/me/app-keys` | The keys not revoked, the newest first, without the keys |
| `POST /api/me/app-keys` `{name}` | 201 `{id, name, key, created_at}`: the only answer that holds the key |
| `DELETE /api/me/app-keys/{id}` | 204: the key is revoked and refused from its next use; 404 for a key of anyone else or already revoked |

- A key is 24 letters and digits (about 143 bits), so old apps can use it as a password.
- `name` names the device, as "Substreamer · telefono": 1 to 100 characters, spaces around it removed.
  Else 422 `invalid_request`.
- Each key in the list has `id`, `name`, `hint` (its last 4 characters), `reenter`, `created_at`, and
  `last_used_at`, `last_ip` and `client` of its last use (null if never used).
- `reenter` is true when another master key encrypted the key: after a lost or changed master key the
  key no longer works, and the user creates a new one for that device. The start goes on.
- Without `app_access` each request answers 403 `forbidden_permission`.

The key is stored encrypted under the master key, with an HMAC-SHA256 lookup value to find an `apiKey`
([database.md](database.md), "Secrets").

The API of the apps signs a request in with `melodico_server::app_auth::authenticate`, which
checks the credentials with `melodico_core::app_keys::verify`:

- `apiKey`: the key found by its lookup value;
- `u`, `t` and `s`: each key of the user is decrypted, and `t` must be the hex MD5 of the key followed
  by `s`;
- `u` and `p`: `p` is the key, in clear or as `enc:` and its hex.

The username is matched whatever its ASCII case, and every comparison takes the same time whatever the
bytes. The account password is never accepted. A revoked key, a key of a disabled user and a key that
another master key encrypted are refused like wrong credentials (`AuthError::Wrong`); a right key of a
user without `app_access` gets `AuthError::Forbidden`. Each use records `last_used_at`, the address
and the parameter `c` (100 characters at most) with the key, at most once a minute.

## Profile and preferences

Open **Settings › Preferences** (`/settings/preferences`) to manage your account, sessions, app keys
and preferences. The Profile menu item and `/profile` lead there too. Account shows when you joined
and how you sign in. Changing a local password signs out other devices by default. Clear the
checkbox to keep them signed in. Appearance and Playback save each change immediately.
Sessions lets you disconnect another browser. Create one key per device under **Keys for the apps** and
copy it before closing the dialog. See [Listening history](privacy.md#listening-history) for
Home statistics and how to clear your plays.

The preferences of the interface are kept on the server for each user, so the user finds them on
every device (`melodico_core::prefs`, stored as JSON in `users.prefs`). The volume stays in the browser.

| Request | What it does |
| --- | --- |
| `GET /api/me/prefs` | Every preference of the signed-in user, the default for those never set |
| `PUT /api/me/prefs` | Replaces them and answers with the new ones; a key left out takes its default |

| Key | Values | Default |
| --- | --- | --- |
| `accent` | `#C6F432`, `#FF6A3D`, `#8C9BFF`, `#2FD3C6` (the colors of the design) | `#C6F432` |
| `cover_size` | `small`, `medium`, `large` | `medium` |
| `album_view` | `grid`, `list` | `grid` |
| `album_favorites_first` | Show favorite albums first in both views | `false` |
| `artist_view` | `grid`, `list`: the view of the Artists page | `grid` |
| `book_view` | `grid`, `list`: the view of the Audiobooks page | `grid` |
| `tracks_columns` | The visible columns of the tracks table, each at most once: `album`, `rating`, `plays`, `last_played`, `genre`, `year`, `added`, `duration`, `quality` | `album`, `rating`, `plays`, `duration`, `quality` |
| `language` | `it`, `en`, `auto` (the language of the browser) | `auto` |
| `nav_collapsed` | `true`, `false`: the sidebar is collapsed | `false` |
| `ambient` | `true`, `false`: the background takes the color of the cover | `true` |
| `stream_quality` | `original`, `320`, `128`, subject to the user's maximum | `original` |
| `replay_gain` | Even volume in the web music player, one of `off`, `track`, `album` | `album` |
| `gapless` | Play music without gaps between tracks, `true` or `false` | `true` |
| `crossfade` | Seconds of overlap between tracks from different albums, one of `0`, `3`, `6`, `10` | `0` |
| `book_speed` | Default audiobook speed, one of `0.8`, `1`, `1.2`, `1.5`, `2` | `1` |
| `book_skip_back` | Seconds to skip back, one of `10`, `15`, `30` | `15` |
| `book_skip_forward` | Seconds to skip forward, one of `15`, `30`, `60` | `30` |
| `book_auto_finish` | For books longer than two minutes, mark a positive position with less than two minutes left as finished | `true` |
| `listening_stats` | Update the rhythm and week on Home | `true` |
| `listening_stats_off_at` | Unix seconds when updates stopped, or null while enabled. The server ignores the submitted value | `null` |

An unknown key, an unknown value or a column given twice is a 422 `invalid_request`, and nothing
changes. Stored preferences that a later version no longer accepts give way to the defaults.

Accounts with access to audiobooks can set all four book preferences in Settings › Preferences.
The server syncs the default speed across devices. The player uses it whenever this browser has
no saved speed for the book, even if playback started elsewhere. Once playback starts, the browser
stores the speed by account and book. Changing a single book’s speed affects only that browser.
If storage is unavailable, the choice lasts for the current page session. Skip intervals apply to
all books immediately.

The user manages their own account (`crates/melodico-server/src/account.rs`):

| Request | What it does |
| --- | --- |
| `PUT /api/me/profile` `{display_name, email}` | Replaces the name (1 to 100 characters, spaces around it removed) and the email (null or empty for none; one `@` between a local part and a domain, no whitespace or control characters, 254 bytes at most); the new profile, as `/api/auth/me` |
| `PUT /api/me/password` `{current, new, revoke_others}` | Replaces the password: `{"revoked": n}`. With `revoke_others: true` the other sessions of the user end; this one stays |

- A key the body does not know, a name or an email not valid: 422 `invalid_request`.
- The new password follows the rules of "Passwords": else 422 `weak_password`.
- A wrong current password: 403 `wrong_password`. Each check of the current password counts towards
  the limits on failed sign-ins of the username, as a sign-in does: delays, then 429
  `too_many_attempts`.
- A user who is not an admin keeps the email that the admin set: another email than the saved one
  (null included) is 403 `email_admin_only`. The same email, which Preferences sends with each new
  name, is fine. Otherwise a user could take the email of another account, and that account at its
  first sign-in with Authentik. An admin sets it in Settings › Users
  (`PUT /api/admin/users/{id}/email`, [Users](#users)).
- For a user of OIDC, Authentik manages the name and the email, and a user without a password of
  melodico has none to change: 403 `managed_by_oidc`.

## Limits on failed sign-ins

`crates/melodico-server/src/limits.rs` counts failed sign-ins in memory, over the last 15 minutes:

- per username, whatever its case: after 5 failures each attempt waits 1 s, then 2, 4, 8 and 16 s at
  most, whether its password is right or not. A sign-in clears the failures of the username;
- per address (an IPv6 client counts as its /64): after 20 failures, 429 `too_many_attempts` with
  `Retry-After`, the seconds until the oldest of them leaves the window.

An attempt counts as a failure as soon as it is let through, and a sign-in takes it back. So attempts
sent in parallel cannot pass the limits: an address gets 20 at most, and the delays of a username add
up, each attempt waiting for the one before it. No attempt waits more than 16 s, well under the API
timeout of 30 s: an attempt that would wait longer gets 429 `too_many_attempts` with `Retry-After`
and does not count. So a username gets one attempt each 16 s at most, however many addresses try it,
and a burst of attempts slows it down without locking it out for longer than its failures last. A
network (an address, or the /64 of an IPv6 client) that signed in as the user in the last 30 days is
never refused on that username: its attempts wait 16 s at most, so an attack from other networks
cannot lock the owner out. The known networks are kept in memory too, so a restart forgets them.

The address comes from `ClientIp` (trusted proxies, [architecture.md](architecture.md)). Failures,
delays and refusals go to the logs with the username and the address, never the password. The counters
start empty at each start of the server. The change of password counts here too. The setup code and the links have
limits of their own, the same as these ([First start](#first-start), [New passwords](#new-passwords)).
The keys of the apps have limits of their own too, the same as these, so that an app that keeps a
revoked key does not lock its user or its address out of the web app; an `apiKey` names no user, so
only its address counts. For the apps only wrong credentials count, once they are checked, and only
they wait or get refused: an app sends many requests at once, every one signed in, and a forgotten
device with a revoked key must not lock out the other apps at its address. Right credentials always
pass, since a key of about 143 bits cannot be guessed.

## The session cookie

- `melodico_session` holds 32 random bytes in base64url. The database keeps only the SHA-256 of the token,
  the id of the session (`melodico_core::sessions`).
- Attributes: `Path=/; HttpOnly; SameSite=Lax`, and `Secure` when `public_url` is `https://`.
- With "Remember this device" (`remember: true`) the cookie has `Max-Age` of 90 days and the session a
  sliding expiry of 90 days. Without it, the cookie ends with the browser and the session after 24 hours
  without use.
- The middleware of `/api` (`crates/melodico-server/src/session.rs`) signs in each request with a valid
  cookie: the session has not expired and its user is not disabled. It records the use (`last_seen_at`)
  at most once a minute; then the expiry slides, and the cookie of "Remember this device" is sent again.
- When a session ends (sign-out, revocation), its open event streams end; the app then reads
  `GET /api/auth/me`, and its 401 opens the sign-in page. The streams of the other sessions of the
  user check their session again and go on without a break. When an admin changes the rights of the
  user, those streams go on with the new rights and send `rights.changed`: the app reloads its data, so
  the sidebar and pages follow the new rights without a reload of the page.
