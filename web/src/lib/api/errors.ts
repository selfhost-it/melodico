import { m } from '../paraglide/messages';

/** An error answer of the REST API: `{ "error": { "code", "message" } }` (docs/architecture.md). */
export class ApiError extends Error {
  constructor(
    readonly status: number,
    /** Stable: the app keys on it. */
    readonly code: string,
    /** For people, in English; it may change. */
    message: string,
    /** The seconds of `Retry-After`, on a 429. */
    readonly retryAfter?: number,
    readonly details?: unknown
  ) {
    super(message);
    this.name = 'ApiError';
  }
}

/** The error of an answer that is not ok. A body that is not the JSON error gets a code from its status. */
export async function toApiError(response: Response): Promise<ApiError> {
  let body: unknown;
  try {
    body = await response.clone().json();
  } catch {
    body = undefined;
  }
  const error = (
    body as { error?: { code?: unknown; message?: unknown; details?: unknown } } | undefined
  )?.error;
  const message = typeof error?.message === 'string' ? error.message : response.statusText;
  const retry = Number.parseInt(response.headers.get('retry-after') ?? '', 10);
  const retryAfter = Number.isNaN(retry) ? undefined : retry;
  if (typeof error?.code === 'string') {
    return new ApiError(response.status, error.code, message, retryAfter, error.details);
  }
  return new ApiError(
    response.status,
    response.status >= 500 ? 'internal' : 'bad_request',
    message
  );
}

/** What the app does about an error: open a page, show a toast. */
export type ErrorActions = { signIn(url: string): void; notify(message: string): void };

/** Why a 403 happened, by code (the codes of crates/melodico-server); texts in web/messages (docs/i18n.md). */
const forbidden: Record<string, () => string> = {
  forbidden: m.api_forbidden_admin,
  forbidden_library: m.api_forbidden_library,
  forbidden_permission: m.api_forbidden_permission,
  listener_readonly: m.api_forbidden_listener,
  cross_origin: m.api_forbidden_cross_origin,
  wrong_password: m.api_forbidden_wrong_password,
  managed_by_oidc: m.api_forbidden_oidc
};

/** The message of the toast of a 403 with `code`, in the language of the interface. */
export function forbiddenMessage(code: string): string {
  return (Object.hasOwn(forbidden, code) ? forbidden[code] : m.api_forbidden_other)();
}

/**
 * A 401 `unauthorized` (no session) opens the sign-in page, which comes back to `here`; a 403 shows
 * why in a toast. Other errors, and a 401 of a wrong password, are for the caller.
 */
export function react(error: ApiError, here: string, actions: ErrorActions): void {
  if (error.status === 401 && error.code === 'unauthorized') {
    if (!here.startsWith('/login')) actions.signIn(`/login?next=${encodeURIComponent(here)}`);
  } else if (error.status === 403) {
    actions.notify(forbiddenMessage(error.code));
  }
}
