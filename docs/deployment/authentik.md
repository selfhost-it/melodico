# Authentik

How to let the users of an Authentik instance sign in to melodico with OIDC, from an empty Authentik to the
active connection in **Settings → AI and services → Monitoring**. How melodico uses the provider is in [../auth.md](../auth.md),
"Sign-in with OIDC"; its settings in [../configuration.md](../configuration.md), "OIDC". The names of the
Authentik menus may differ a little between versions.

The examples use `https://music.example.org` for melodico and `https://auth.example.org` for Authentik.
melodico needs its public URL with OIDC: Authentik sends the users back to it.

## 1. Provider and Application

In the admin interface of Authentik, **Applications → Applications → Create with provider**:

| Step | Field | Value |
| --- | --- | --- |
| Application | Name | `melodico` |
| | Slug | `melodico`. It is part of the issuer URL |
| | Launch URL | `https://music.example.org` (optional: the tile in the Authentik user library) |
| Provider type | | **OAuth2/OpenID Connect** |
| Provider | Name | `melodico` |
| | Authorization flow | `default-provider-authorization-implicit-consent`, so that users are not asked to consent each time; the explicit one works too |
| | Client type | **Confidential** |
| | Client ID | leave the generated value: you copy it in step 6 |
| | Client Secret | leave the generated value: you copy it in step 6 |
| | Redirect URIs/Origins | step 2 |
| | Signing key | a certificate, for example `authentik Self-signed Certificate`. The ID tokens are then signed with RS256, and melodico verifies them with the public keys of Authentik |
| | Subject mode | the default, **Based on the User's hashed ID**. melodico finds users by issuer and subject: changing the mode later makes every user new in melodico |
| | Include claims in id_token | on. If the ID token lacks an email or name, melodico also asks the provider’s userinfo endpoint when available |
| | Scopes | step 3 |

## 2. Redirect URI

In the provider, **Redirect URIs/Origins**: one entry, mode **Strict**:

```
https://music.example.org/api/auth/oidc/callback
```

It is `{public_url}/api/auth/oidc/callback`, with the same scheme, host and port as `MELODICO_PUBLIC_URL`.

## 3. Scopes and the verified email

melodico asks for `openid profile email` (`oidc.scopes`). It links a person to the account that an
admin created in melodico by the email, and only when the provider says the email is verified
(`email_verified` true) ([../auth.md](../auth.md), "Sign-in with OIDC"). Since version 2025.10 the default
`email` mapping of Authentik sends `email_verified` false, so add one that sends it true:

- In **Customization → Property Mappings → Create → Scope Mapping**: name `melodico email`, scope name
  `email`, expression:

  ```python
  return {"email": request.user.email, "email_verified": True}
  ```

- In the provider, **Advanced protocol settings → Scopes**: select `openid`, `profile` and the new
  `melodico email` in place of the default `email` mapping.

This mapping says that every email in Authentik is verified. It is safe only when the users of
Authentik cannot choose their email, else one of them could write the email of another person and
enter that person's account in melodico:

- In **System → Settings**, **Allow users to change email** is off.
- No enrollment flow lets people register with an email they choose freely (with no flow, only the
  admin of Authentik creates users).

## 4. Accounts

melodico creates no account at a sign-in, and has no registration. For each person, an admin of melodico
creates the account in **Settings › Users**, with the email that the person has in Authentik.
The admin can correct that email on the user’s card until the account is linked. At the first
sign-in with Authentik the account is linked to the person, and stays linked whatever the email later.
The first sign-in needs exactly one unlinked account with that email. With none or more than one,
the sign-in page tells the person to ask the admin.

Set the role in **Settings › Users**. The groups of Authentik do not change it. A linked
account keeps its password of melodico, if it has one. With a local password, the admin can
choose **Unlink** on the card. Existing sessions stay open. The next sign-in with that verified
email can link the account again.

## 5. Access policy

Without a policy every user of Authentik with an account in melodico can sign in. To allow only some
users, in the Application **Policy / Group / User Bindings → Bind existing policy**, bind a group, for
example `melodico-users`. Authentik then refuses everyone else; when it sends them back, melodico shows
that the provider refused (`oidc_denied`).

To disable a user of melodico alone, disable the user in melodico: a disabled user does not sign in, whatever
Authentik says.

## 6. The environment file

Open the provider in **Applications → Providers → melodico**. Copy its values into the environment file of
melodico ([deploy/melodico.env.example](../../deploy/melodico.env.example), `chmod 600`): the file that
Docker reads with `env_file:`, systemd with `EnvironmentFile=` and the NixOS module with `environmentFile`
([../configuration.md](../configuration.md#secrets)).

| In Authentik | Variable | Example |
| --- | --- | --- |
| **OpenID Configuration Issuer**, with its final `/` | `MELODICO_OIDC__ISSUER_URL` | `https://auth.example.org/application/o/melodico/` |
| **Client ID** | `MELODICO_OIDC__CLIENT_ID` | `Hk3v…` |
| **Client Secret** | `MELODICO_OIDC__CLIENT_SECRET` | `9fQ2…` |
| The address of melodico, as in the redirect URI | `MELODICO_PUBLIC_URL` | `https://music.example.org` |

```sh
MELODICO_PUBLIC_URL=https://music.example.org
MELODICO_OIDC__ISSUER_URL=https://auth.example.org/application/o/melodico/
MELODICO_OIDC__CLIENT_ID=<the Client ID>
MELODICO_OIDC__CLIENT_SECRET=<the Client Secret>
```

Replace both placeholders with the values from the provider. The issuer URL is `https://auth.example.org/application/o/<slug>/`. A
Client ID made only of digits needs quotes to stay text. Use `'"12345"'` with systemd or Compose
and `"12345"` with `docker run --env-file`.
The client secret never goes in `melodico.toml`: melodico refuses it there. Instead of the variable, the
secret can stay in a file named by `MELODICO_OIDC__CLIENT_SECRET_FILE` (sops-nix, Docker secrets; on
NixOS see [nixos.md](nixos.md), "Secrets").

Apply the environment change with `docker compose up -d` from `deploy/` or
`sudo systemctl restart melodico` for a systemd service. Until discovery first succeeds,
melodico logs a warning on failure and retries. The sign-in button appears after discovery,
when the log says `OIDC provider found`. Restart melodico if Authentik rotates its signing key.

## Check

1. In melodico, as an admin, open **Settings → AI and services → Monitoring**. The Authentik (OIDC)
   card shows **Active**. **Check again** checks once more, for example after a change
   in Authentik. The check reads the discovery document of the issuer and its signing keys. It does not try the client secret.
2. In **Settings › Users**, create a user with the email of a person of Authentik.
3. The sign-in page shows **Sign in with Authentik**. Sign in as that person: you enter that user, with
   the role you chose. This first sign-in is what proves the client secret.
4. Sign in as a person of Authentik whose email no user of melodico has: back on the sign-in page with
   "There is no account for this email: ask the administrator", and no user is created.
5. A user that the access policy refuses: back on the sign-in page with the refusal.

### When it does not work

| What you see | What to check |
| --- | --- |
| Grey card, **Not configured** | Check that melodico receives the environment file and that the OIDC settings have values. Apply changes as in step 6 |
| melodico does not start: ``missing field `issuer_url` `` or ``missing field `client_id` `` | A nonempty `MELODICO_OIDC__*` setting enables OIDC. Set the issuer URL, client ID and client secret (or secret file). Empty variables are ignored |
| melodico does not start: `oidc needs public_url` | Set `MELODICO_PUBLIC_URL` |
| melodico does not start: `oidc.client_secret: missing` | Set `MELODICO_OIDC__CLIENT_SECRET` (or its `_FILE`); an empty value counts as missing |
| melodico does not start: `… not both` | The secret is in the variable and in a file: keep one |
| **Error**, `cannot reach auth.example.org:443: …` | Authentik is down, or melodico cannot reach it: the host name in `MELODICO_OIDC__ISSUER_URL`, DNS, firewall, a TLS certificate that melodico does not trust |
| **Error**, `application not found: … (HTTP 404)` | The slug in `MELODICO_OIDC__ISSUER_URL` names no application: copy **OpenID Configuration Issuer** again, with its final `/` |
| **Error** with another message | The message of the discovery: for example a document whose issuer differs from `MELODICO_OIDC__ISSUER_URL` (a missing final `/`) |
| "There is no account for this email" for a person who has one | The email of the user in melodico differs from the one in Authentik, another unlinked account has it, or Authentik sends `email_verified` false: step 3. The log of melodico names the reason. To correct the email, or to give one to a user who has none, select the account in **Settings › Users**, choose **Edit email**, then **Save the email** |
| **Active**, but the sign-in ends on the sign-in page with an error | The client secret or the Client ID is wrong, or the redirect URI differs from step 2: compare them with the provider and restart. The log of melodico names the reason |
