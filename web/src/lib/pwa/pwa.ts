import { updated } from '$app/state';

/**
 * The installable app, only in a secure context: the server has an `https://` `public_url`
 * (`secure_context` of /api/server/info) and the browser agrees. Then the page links the manifest and
 * registers the service worker; otherwise it links no manifest and removes a worker left from before,
 * with its cache.
 */
export async function setupPwa(serverSecure: boolean): Promise<void> {
  if (serverSecure && window.isSecureContext) {
    linkManifest();
    const registration = await navigator.serviceWorker.register('/service-worker.js', {
      type: import.meta.env.DEV ? 'module' : 'classic'
    });
    // A new deploy brings a new worker: the layout shows its toast without waiting for the poll.
    registration.addEventListener('updatefound', () => {
      if (navigator.serviceWorker.controller) void updated.check();
    });
  } else if ('serviceWorker' in navigator) {
    for (const registration of await navigator.serviceWorker.getRegistrations()) {
      await registration.unregister();
    }
    for (const key of await caches.keys()) if (key.startsWith('shell-')) await caches.delete(key);
  }
}

function linkManifest(): void {
  if (document.querySelector('link[rel="manifest"]')) return;
  const link = document.createElement('link');
  link.rel = 'manifest';
  link.href = '/manifest.webmanifest';
  document.head.append(link);
}
