/**
 * WebKit reports a request to the server of the tests that a navigation, a reload or the closing of the
 * page cuts short as blocked "due to access control checks", though no CORS is involved: the live events
 * (`/api/events`) at a reload, or any `/api/` query still loading when the test moves on. The
 * text reads "Fetch API cannot load http://<host>/api/…" or, as Playwright gets it, "/<host>/api/…".
 * Only the `/api/` of `baseURL`: a block of another origin stays an error.
 */
export function cutRequest(baseURL: string): RegExp {
  const host = new URL(baseURL).host.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  return new RegExp(
    `^(?:(?:Fetch API|EventSource) cannot load https?:/)?/${host}/api/\\S* due to access control checks\\.?$`
  );
}
