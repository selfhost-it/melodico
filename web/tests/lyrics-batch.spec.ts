import type { Page } from '@playwright/test';
import type { components } from '../src/lib/api/schema';
import { checkA11y, expect, signIn, test } from './fixtures';
import { issue, list } from './issues';
import { emit, trackEvents } from './track-events';

const pageUrl = '/settings/library';
const api = '/api/admin/lyrics/batch';
const kind = 'lyrics_batch';
const job = {
  id: 8,
  state: 'running',
  error: null,
  finished_at: null,
  counters: {
    total: 6,
    done: 2,
    synced: 1,
    plain: 0,
    instrumental: 1,
    missing: 0,
    kept: 0,
    unusable: 0,
    skipped: 0,
    pending: 0,
    retry_at: 0
  }
};

// Only the synthetic local server is reachable. Its real lookup mode stays off.
async function setup(page: Page, folder = false) {
  await signIn(page);
  await trackEvents(page);
  const status: components['schemas']['LyricsBatchStatus'] = { enabled: true, job: null };
  const writes: unknown[] = [];
  const checks: string[] = [];
  const counts = {
    total: 30,
    synced: 10,
    plain: 6,
    instrumental: 4,
    missing: 10,
    todo: 7,
    recent: 1,
    untagged: 2,
    unavailable: 0
  };
  await page.route('**' + api + '**', async (route) => {
    const req = route.request();
    if (req.url().endsWith('/counts')) return route.fulfill({ json: counts });
    if (req.url().endsWith('/status')) return route.fulfill({ json: status });
    if (req.method() === 'GET') {
      checks.push(req.method());
      return route.fulfill({
        json: {
          counts: { ...counts, synced: 11, missing: 9, todo: 6 },
          storage: folder ? 'album' : 'data',
          revision: 'checked',
          enabled: true
        }
      });
    }
    if (req.method() === 'DELETE') {
      writes.push('stop');
      status.job = { ...job, state: 'cancelled' };
      return route.fulfill({ status: 202, body: '' });
    }
    const request = req.postDataJSON();
    writes.push(request);
    status.job = { ...job, id: request.resume ? 9 : 8 };
    await route.fulfill({ status: 202, json: { job_id: status.job.id } });
  });
  return { writes, checks, status, counts };
}

for (const locale of ['it-IT', 'en-US']) {
  test.describe(locale, () => {
    const it = locale === 'it-IT';
    test.use({ locale, viewport: it ? { width: 390, height: 844 } : { width: 1440, height: 960 } });

    test('review and cancel offline, then confirm, stop and resume the same selection', async ({
      page
    }) => {
      const { writes, checks, status, counts } = await setup(page, it);
      await page.goto(pageUrl);
      const group = page.getByRole('region', { name: it ? 'Testi mancanti' : 'Missing lyrics' });
      const button = group.getByRole('button', {
        name: it ? 'Cerca testi mancanti' : 'Look up missing lyrics'
      });
      await expect(group).toContainText(it ? 'Con testo: 16' : 'With lyrics: 16');
      await expect(group).toContainText(it ? 'Da cercare: 7' : 'To look up: 7');
      expect(checks).toEqual([]);
      await button.press('Enter');
      const dialog = page.getByRole('dialog');
      const cancel = dialog.getByRole('button', { name: it ? 'Annulla' : 'Cancel' });
      await expect(cancel).toBeFocused();
      await expect(dialog).toContainText(it ? 'Brani da cercare: 6' : 'Tracks to look up: 6');
      for (const phrase of it
        ? [
            'lrclib.net',
            'titolo e artista originali',
            'album e durata',
            'indirizzo IP del server',
            'parte della tua raccolta',
            'Cartella della musica'
          ]
        : [
            'lrclib.net',
            'original title and artist',
            'album and duration',
            'server IP address',
            'part of your collection',
            'Database'
          ]) {
        await expect(dialog).toContainText(phrase);
      }
      await checkA11y(page);
      await cancel.press('Enter');
      await expect(button).toBeFocused();
      await button.click();
      const start = dialog.getByRole('button', {
        name: it ? 'Avvia la ricerca' : 'Start the search'
      });
      await expect(start).toBeEnabled();
      expect(checks).toEqual(['GET', 'GET']);
      expect(writes).toEqual([]);
      await start.click();
      await expect(dialog).toHaveCount(0);
      const bar = group.getByRole('progressbar');
      await expect(bar).toHaveAccessibleName(it ? /2 di 6/ : /2 of 6/);
      expect(writes).toEqual([{ confirm: true, revision: 'checked' }]);

      const counters = { ...job.counters, retry_at: Date.now() + 60_000 };
      await emit(page, { name: 'job.progress', data: { kind, id: job.id, percent: 33, counters } });
      await expect(group).toContainText(
        it ? 'LRCLIB chiede di rallentare' : 'LRCLIB asked to slow down'
      );
      await checkA11y(page);
      await group.getByRole('button', { name: it ? 'Interrompi' : 'Stop' }).click();
      await emit(page, { name: 'job.finished', data: { kind, id: job.id, state: 'cancelled' } });
      const resume = group.getByRole('button', { name: it ? 'Riprendi' : 'Resume' });
      await expect(resume).toBeEnabled();
      await page.reload();
      await expect(bar).toHaveAccessibleName(it ? /Ricerca interrotta/ : /Search stopped/);
      await resume.click();
      await expect(bar).toHaveAccessibleName(it ? /in corso/ : /Looking up/);
      expect(writes).toEqual([
        { confirm: true, revision: 'checked' },
        'stop',
        { confirm: true, resume: 8 }
      ]);
      status.job = {
        ...job,
        id: 9,
        state: 'done',
        finished_at: Math.floor(Date.now() / 1000),
        counters: { ...job.counters, done: 6, plain: 2, unusable: 1, kept: 1, pending: 1 }
      };
      Object.assign(counts, { todo: 0, plain: 11, instrumental: 5, missing: 4, recent: 2 });
      await emit(page, { name: 'job.finished', data: { kind, id: 9, state: 'done' } });
      await expect(group).toContainText(it ? 'Ricerca completata' : 'Search completed');
      await expect(group).toContainText(it ? 'Trovati: 3' : 'Found: 3');
      await expect(group).toContainText(
        it ? 'senza testo utilizzabile: 1' : 'without usable lyrics: 1'
      );
      await expect(group).toContainText(it ? 'lasciati intatti: 1' : 'left untouched: 1');
      await expect(group).toContainText(it ? 'In attesa nel database' : 'Waiting in the database');
      await expect(group.getByRole('link')).toHaveAttribute('href', pageUrl + '#sync-problems');
      await expect(button).toHaveCount(0);
      await checkA11y(page);
    });
  });
}

test.describe('provider and library availability', () => {
  test.use({ locale: 'en-US' });
  test('off, empty, transient failure and disabled during the search', async ({ page }) => {
    const { writes, checks, status, counts } = await setup(page);
    status.enabled = false;
    await page.goto(pageUrl);
    const group = page.getByRole('region', { name: 'Missing lyrics' });
    const lookup = group.getByRole('button', { name: 'Look up missing lyrics' });
    await expect(lookup).toBeDisabled();
    await expect(group.getByRole('link')).toHaveAttribute('href', '/settings/services#lyrics');
    await checkA11y(page);
    status.enabled = true;
    counts.todo = 0;
    await page.reload();
    await expect(group).toContainText('No lyrics to look up.');
    await expect(lookup).toHaveCount(0);
    status.job = { ...job, state: 'failed', error: 'LRCLIB unavailable' };
    await page.reload();
    const resume = group.getByRole('button', { name: 'Resume' });
    await expect(group).toContainText('LRCLIB is not responding');
    await expect(resume).toBeEnabled();
    status.enabled = false;
    await emit(page, { name: 'settings.changed', data: { sections: ['lyrics'] } });
    await expect(group).toContainText('Search stopped, LRCLIB turned off');
    await expect(resume).toBeDisabled();
    expect(checks).toEqual([]);
    expect(writes).toEqual([]);
    await checkA11y(page);
  });
});

test.describe('independent initial reads', () => {
  test.use({ locale: 'en-US' });
  for (const slow of ['counts', 'status']) {
    test('renders both results when ' + slow + ' arrives last', async ({ page }) => {
      const { writes } = await setup(page);
      const release = Promise.withResolvers<void>();
      await page.route('**' + api + '/' + slow, async (route) => {
        await release.promise;
        await route.fallback();
      });
      const first = page.waitForResponse('**' + api + (slow === 'counts' ? '/status' : '/counts'));
      await page.goto(pageUrl);
      await first;
      const group = page.getByRole('region', { name: 'Missing lyrics' });
      await expect(group).toContainText('Loading');
      release.resolve();
      await expect(group.getByRole('button', { name: 'Look up missing lyrics' })).toBeEnabled();
      expect(writes).toEqual([]);
      await checkA11y(page);
    });
  }
});

test.describe('a job finishes during the first reads', () => {
  test.use({ locale: 'en-US' });
  test('discards the older status and counts together', async ({ page }) => {
    const { counts, status } = await setup(page);
    const release = Promise.withResolvers<void>();
    const pending = ['counts', 'status'].map(async (key) => {
      const first = Promise.withResolvers<void>();
      await page.route(
        '**' + api + '/' + key,
        async (route) => {
          const json = structuredClone(key === 'status' ? status : counts);
          first.resolve();
          await release.promise;
          // An aborted request may already be gone by the time the reply is ready.
          await route.fulfill({ json }).catch(() => {});
        },
        { times: 1 }
      );
      return first.promise;
    });
    const connected = page.waitForResponse('**/api/events');
    await page.goto(pageUrl);
    await Promise.all([...pending, connected]);
    status.job = { ...job, state: 'cancelled' };
    counts.todo = 4;
    await emit(page, { name: 'job.finished', data: { kind, id: job.id, state: 'cancelled' } });
    release.resolve();
    const group = page.getByRole('region', { name: 'Missing lyrics' });
    await expect(group).toContainText('To look up: 4');
    await expect(group).toContainText('Search stopped');
    await expect(group.getByRole('button', { name: 'Resume' })).toBeEnabled();
    await checkA11y(page);
  });
});

test.describe('pending writes in Library management', () => {
  test.use({ locale: 'en-US' });
  async function pendingWrites(page: Page) {
    const { status, writes } = await setup(page, true);
    status.job = job;
    const alerts = [issue(1, 'access', 'Example')];
    alerts[0].reason = 'permission_denied';
    alerts[0].category = 'lyrics';
    await list(page, alerts);
    const access = '**/api/admin/library/access';
    const report: components['schemas']['MediaAccess'] = {
      preliminary: { root: 'music', access: 'appears_writable', reason: null, checked_at: 10 },
      last_probe: null,
      partial: false,
      affected_works: 0,
      problems: []
    };
    await page.route(access, (route) => route.fulfill({ json: [report] }));
    await page.route(access + '/music', async (route) => {
      expect(route.request().postDataJSON().action).toBe('recheck');
      status.job!.counters.pending = 0;
      alerts[0].resolved_at = 250;
      report.problems = [];
      report.affected_works = 0;
      await route.fulfill({ json: report });
    });
    const blockFolder = () => {
      report.affected_works = 1;
      report.problems = [
        { work_id: 1, folder: 'Example', reason: 'permission_denied', stage: 'write' }
      ];
    };
    return { status, writes, access, blockFolder };
  }

  test('a successful recheck supersedes stale pending counts in later progress events', async ({
    page
  }) => {
    const { status, writes, blockFolder } = await pendingWrites(page);
    const counters = { ...job.counters, done: 1, total: 5, instrumental: 0, pending: 1 };
    status.job = { ...job, counters: { ...counters } };
    blockFolder();
    const connected = page.waitForResponse('**/api/events');
    await page.goto(pageUrl);
    await connected;
    const group = page.getByRole('region', { name: 'Missing lyrics' });
    await expect(group).toContainText('1 of 5');
    const progress = (done: number) =>
      emit(page, {
        name: 'job.progress',
        data: {
          kind,
          id: job.id,
          percent: done * 20,
          counters: { ...counters, done, plain: done - 1 }
        }
      });
    await progress(1);
    await expect(group).toContainText('Waiting in the database');
    const issues = page.locator('#sync-problems');
    await issues.getByRole('button', { name: /Check again/ }).click();
    await expect(group).not.toContainText('Waiting in the database');
    await progress(2);
    await expect(group).toContainText('2 of 5');
    await expect(group).not.toContainText('Waiting in the database');
    expect(writes).toEqual([]);
    await checkA11y(page);
  });

  test('a search ends on another tab, then Check again publishes its pending result', async ({
    page
  }) => {
    const { status, writes, access, blockFolder } = await pendingWrites(page);
    const first = page.waitForResponse(access);
    await page.goto('/settings/configuration');
    await first;
    await expect(page.getByRole('region', { name: 'Data storage' })).toBeVisible();
    status.job = {
      ...job,
      state: 'done',
      finished_at: Math.floor(Date.now() / 1000),
      counters: { ...job.counters, pending: 1, plain: 4, done: 6 }
    };
    blockFolder();
    await emit(page, { name: 'job.finished', data: { kind, id: job.id, state: 'done' } });
    await page.getByRole('tab', { name: /Library management/ }).click();
    const group = page.getByRole('region', { name: 'Missing lyrics' });
    const details = group.getByRole('link', { name: 'Show details' });
    await expect(group).toContainText('Waiting in the database');
    await details.click();
    const issues = page.locator('#sync-problems');
    await expect(issues).toContainText('Example');
    await issues.getByRole('button', { name: /Check again/ }).click();
    await expect(issues).toContainText('No problems to check.');
    await expect(group).not.toContainText('Waiting in the database');
    await expect(details).toHaveCount(0);
    expect(writes).toEqual([]);
    await checkA11y(page);
  });
});
