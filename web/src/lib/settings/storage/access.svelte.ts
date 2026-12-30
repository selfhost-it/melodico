import { api, body, keys, queryClient } from '../../api';
import type { components } from '../../api/schema';
import type { ServerAdminInfo } from '../settings';
import type { LibraryRoot } from '../tabs';

export type Report = components['schemas']['MediaAccess'];
type Action = components['schemas']['MediaCheckAction'];

export class RootCheck {
  report = $state.raw<Report>();
  testing = $state(false);
  reading = $state(false);
  failed = $state(false);
  #latest = 0;
  #pending?: Promise<void>;

  get pending() {
    return this.#pending;
  }

  constructor(readonly library: LibraryRoot) {}

  // A slow initial read or a previous selection cannot replace a newer check.
  async update(request: Promise<Report | undefined>, test: boolean) {
    const attempt = ++this.#latest;
    this.testing = test;
    this.reading = !test;
    this.failed = false;
    try {
      const report = await request;
      if (attempt === this.#latest) this.report = report;
    } catch {
      if (attempt === this.#latest) this.failed = true;
    } finally {
      if (attempt === this.#latest) this.reading = this.testing = false;
    }
  }

  check(action: Action) {
    if (action === 'recheck' && this.testing) return;
    const request = api.POST('/api/admin/library/access/{library}', {
      params: { path: { library: this.library } },
      body: { action }
    });
    const attempt = this.update(request.then(body), true);
    this.#pending = attempt;
    return attempt.finally(() => {
      if (this.#pending === attempt) {
        this.#pending = undefined;
        void queryClient.invalidateQueries({ queryKey: keys.issues });
      }
    });
  }
}

export class AccessChecks {
  readonly music = new RootCheck('music');
  readonly audiobooks = new RootCheck('audiobooks');
  readonly roots: LibraryRoot[];

  constructor(libraries: readonly string[]) {
    this.roots = (['music', 'audiobooks'] as const).filter((root) => libraries.includes(root));
  }

  async read(signal?: AbortSignal) {
    if (!this.roots.length) return;
    // A settings refresh must not supersede a real probe or read its previous result.
    while (this.roots.some((root) => this[root].pending)) {
      await Promise.all(this.roots.map((root) => this[root].pending));
      if (signal?.aborted) return;
    }
    const request = api.GET('/api/admin/library/access', { signal }).then(body);
    for (const root of this.roots) {
      void this[root].update(
        request.then((all) => all.find((item) => item.preliminary.root === root)),
        false
      );
    }
  }

  configured(server: ServerAdminInfo) {
    return this.roots.filter(
      (root) => server[`${root}_dir`] && this[root].report?.preliminary.access !== 'unconfigured'
    );
  }
}
