/** The first admin as step 3 of the setup asks for it. */
export type NewAdmin = { username: string; email: string; password: string; confirm: string };

export type Requirement = 'username' | 'email' | 'password' | 'match';

/** The longest email address, in bytes (RFC 5321), as the server checks it. */
const EMAIL_LIMIT = 254;

/**
 * An email as the server takes it (crates/melodico-server/src/account.rs): one `@` between a local part
 * and a domain, no spaces.
 */
export function looksLikeEmail(email: string): boolean {
  const at = email.indexOf('@');
  return (
    new TextEncoder().encode(email).length <= EMAIL_LIMIT &&
    !/[\s\p{Cc}]/u.test(email) &&
    at > 0 &&
    at < email.length - 1 &&
    !email.slice(at + 1).includes('@')
  );
}

export function accountRequirements(admin: Omit<NewAdmin, 'confirm'>) {
  const username = admin.username.trim();
  const email = admin.email.trim();
  const length = [...admin.password].length;
  return [
    { key: 'username', met: username !== '' },
    { key: 'email', met: email === '' || looksLikeEmail(email) },
    {
      key: 'password',
      met: length >= 10 && length <= 128 && admin.password.toLowerCase() !== username.toLowerCase()
    }
  ] as const;
}

/**
 * The rules of the server for the first admin, in the order of the list on the page: a username that
 * is not empty, an email only if written, a password of 10 to 128 characters that is not the username
 * (docs/auth.md, "Passwords"), and the same password twice.
 */
export function requirements(admin: NewAdmin): { key: Requirement; met: boolean }[] {
  return [
    ...accountRequirements(admin),
    { key: 'match', met: admin.password !== '' && admin.password === admin.confirm }
  ];
}
