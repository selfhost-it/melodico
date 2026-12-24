import type { Page } from '@playwright/test';

/** Drive this tab's stream without sending anything to other sessions. */
export function trackEvents(page: Page, playlist?: number) {
  return page.addInitScript((playlist) => {
    window.EventSource = class extends EventSource {
      constructor(url: string | URL, options?: EventSourceInit) {
        super(url, options);
        // Other workers sharing playlists can trigger extra reads during a request count.
        if (playlist !== undefined) {
          this.addEventListener('playlist.changed', (event) => {
            if (JSON.parse((event as MessageEvent).data).id !== playlist)
              event.stopImmediatePropagation();
          });
        }
        const emit = (event: Event) => {
          const { name, data } = (event as CustomEvent).detail;
          this.dispatchEvent(new MessageEvent(name, { data: JSON.stringify(data) }));
        };
        window.addEventListener('simulate', emit);
        this.close = () => {
          window.removeEventListener('simulate', emit);
          super.close();
        };
      }
    };
  }, playlist);
}

export function emit(page: Page, ...events: { name: string; data?: unknown }[]) {
  return page.evaluate((events) => {
    for (const detail of events) window.dispatchEvent(new CustomEvent('simulate', { detail }));
  }, events);
}
