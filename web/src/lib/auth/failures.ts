import { ApiError } from '../api/errors';
import { m } from '../paraglide/messages';

// What the pages of sign-in, setup and new password tell about a failure: the
// codes of docs/auth.md, texts in web/messages.

/** The wait of a 429 when it has no `Retry-After`: the window of the limits is minutes long. */
const DEFAULT_WAIT = 30;

const texts: Record<string, () => string> = {
  invalid_credentials: m.auth_invalid_credentials,
  oidc_unavailable: m.auth_oidc_unavailable,
  oidc_denied: m.auth_oidc_denied,
  oidc_failed: m.auth_oidc_failed,
  oidc_no_account: m.auth_oidc_no_account,
  account_disabled: m.auth_account_disabled,
  managed_by_oidc: m.api_forbidden_oidc,
  invalid_setup_code: m.auth_invalid_setup_code,
  folder_unreadable: m.setup_folder_unreadable,
  invalid_username: m.login_username_missing,
  weak_password: m.auth_weak_password,
  username_taken: m.auth_username_taken,
  link_not_found: m.link_not_found,
  link_expired: m.link_expired,
  link_used: m.link_used,
  cross_origin: m.api_forbidden_cross_origin
};

/** The text of an error code, such as the `oidc_error` of the sign-in page. */
export function codeMessage(code: string): string {
  return (Object.hasOwn(texts, code) ? texts[code] : m.error_generic)();
}

/** The text of a 429 that asks to wait `seconds`: in seconds under a minute, else in minutes. */
export function tooMany(seconds: number): string {
  if (seconds < 60) return m.auth_too_many({ count: seconds });
  return m.auth_too_many_minutes({ count: Math.ceil(seconds / 60) });
}

/** The button of the sign-in while it waits `seconds`, as `tooMany`. */
export function waitLabel(seconds: number): string {
  if (seconds < 60) return m.login_wait({ count: seconds });
  return m.login_wait_minutes({ count: Math.ceil(seconds / 60) });
}

/** Where this browser keeps when a sign-in may start again, so a reload keeps the wait. */
const RETRY_KEY = 'melodico.login.retry-at';

/** Remembers that a sign-in may start again at `at` (ms); a time past forgets it. */
export function saveRetryAt(at: number): void {
  try {
    if (at > Date.now()) localStorage.setItem(RETRY_KEY, String(at));
    else localStorage.removeItem(RETRY_KEY);
  } catch {
    // Storage off: the wait lasts as long as the page.
  }
}

/** When a sign-in may start again (ms), 0 if this browser knows of no wait. */
export function loadRetryAt(): number {
  try {
    const at = Number(localStorage.getItem(RETRY_KEY));
    return Number.isFinite(at) ? at : 0;
  } catch {
    return 0;
  }
}

/** The seconds a 429 asks to wait; 0 for any other failure. */
export function waitOf(error: unknown): number {
  if (!(error instanceof ApiError) || error.status !== 429) return 0;
  return error.retryAfter ?? DEFAULT_WAIT;
}

/**
 * The text of a failed request: a network error or a proxy without its server is "server not
 * reachable", a 429 tells how long to wait, a known code its text.
 */
export function failureMessage(error: unknown): string {
  if (!(error instanceof ApiError) || [502, 503, 504].includes(error.status)) {
    return m.auth_offline();
  }
  if (error.status === 429) return tooMany(waitOf(error));
  return codeMessage(error.code);
}

/** True for a link to a new password that does not work (docs/auth.md). */
export function brokenLink(error: unknown): boolean {
  return error instanceof ApiError && error.code.startsWith('link_');
}

/** Open a local destination after signing in, using Home for auth pages or invalid paths. */
export function nextPage(next: string | null): string {
  if (!next?.startsWith('/')) return '/';
  // The URL parser drops tabs and newlines and reads `\` as `/`: only the origin it finds tells.
  const site = 'http://melodico.invalid';
  try {
    const url = new URL(next, site);
    if (url.origin !== site) return '/';
    if (/^\/(?:login|setup|reset-password)(?:\/|$)/.test(decodeURI(url.pathname))) return '/';
    return url.pathname + url.search + url.hash;
  } catch {
    // The URL may be malformed, as in `//[`, or the pathname may contain a broken escape.
    return '/';
  }
}
