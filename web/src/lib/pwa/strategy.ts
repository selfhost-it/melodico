/** The paths of the server (crates/melodico-server/src/spa.rs): the worker never answers them. */
const SERVER = ['/api', '/rest', '/healthz', '/metrics'];

/**
 * How the service worker answers a request: `shell`, a file of the build, from its cache;
 * `page`, a page of the app (index.html), from the network first; `undefined`, the browser fetches
 * it as if there were no worker. So no answer of the API, no audio and no image is ever cached.
 */
export function strategy(
  request: { method: string; url: string; mode: string },
  origin: string,
  shell: ReadonlySet<string>
): 'shell' | 'page' | undefined {
  const url = new URL(request.url);
  if (request.method !== 'GET' || url.origin !== origin) return undefined;
  if (SERVER.some((p) => url.pathname === p || url.pathname.startsWith(`${p}/`))) return undefined;
  if (shell.has(url.pathname)) return 'shell';
  return request.mode === 'navigate' ? 'page' : undefined;
}
