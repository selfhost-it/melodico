<script lang="ts">
  import { createQuery } from '@tanstack/svelte-query';
  import { untrack } from 'svelte';
  import { api, body, keys } from '../../api';
  import Button from '../../components/Button.svelte';
  import ProgressBar from '../../components/ProgressBar.svelte';
  import { formatDayTime, formatNumber } from '../../i18n/format';
  import { m } from '../../paraglide/messages';
  import { settingsHref } from '../tabs';
  import type { AccessChecks } from './access.svelte';

  let { access }: { access: AccessChecks } = $props();
  const report = createQuery(() => ({
    queryKey: [...keys.jobs, 'transfer'],
    queryFn: async ({ signal }) => body(await api.GET('/api/admin/library/transfer', { signal })),
    refetchInterval: (q) => (q.state.data?.last?.state === 'running' ? 1000 : false)
  }));
  const job = $derived(report.data?.last);
  const running = $derived(job?.state === 'running');
  let busy = $state(false);
  let failed = $state(false);
  let previous: typeof job;
  $effect(() => {
    const current = job;
    // A quick export or resume may finish before the first poll sees it running.
    if (
      current &&
      !running &&
      previous !== undefined &&
      (current.id !== previous?.id || current.state !== previous.state)
    )
      untrack(() => access.read());
    previous = current;
  });

  async function control() {
    if (!job || busy) return;
    busy = true;
    failed = false;
    try {
      await api.POST('/api/admin/library/transfer', {
        body: { job_id: job.id, action: running ? 'stop' : 'resume' }
      });
    } catch {
      failed = true;
    } finally {
      await report.refetch();
      busy = false;
    }
  }
</script>

{#if job}
  {@const done = job.written + job.kept + job.failed}
  {@const progress = { done: formatNumber(done), total: formatNumber(job.total) }}
  <section>
    <div role="status">
      {#if job.state === 'done'}
        {@const when = job.finished_at ? formatDayTime(new Date(job.finished_at * 1000)) : ''}
        <strong class:error={job.failed > 0}>
          {job.failed ? m.export_done_errors({ when }) : m.export_done({ when })}
        </strong>
        <span>
          {m.export_result({
            written: formatNumber(job.written),
            kept: formatNumber(job.kept),
            failed: formatNumber(job.failed)
          })}
        </span>
      {:else if running}
        <strong>{m.export_running(progress)}</strong>
        <ProgressBar value={done} max={job.total} label={m.export_running(progress)} />
        <span>{m.job_background()}</span>
      {:else}
        <strong class:error={job.full}>
          {job.full ? m.export_full(progress) : m.export_stopped(progress)}
        </strong>
        <span>{job.full ? m.export_full_hint() : m.export_stopped_hint()}</span>
      {/if}
      {#if failed || report.isError}<span role="alert" class="error">
          {m.settings_job_failed()}
        </span>{/if}
    </div>
    {#if job.state !== 'done'}
      <Button disabled={busy} onclick={control}>{running ? m.job_stop() : m.job_resume()}</Button>
    {:else if job.failed}
      <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- settingsHref resolves the section -->
      <a class="btn btn-secondary" href={settingsHref('library') + '#sync-problems'}>
        {m.storage_details()}
      </a>
    {/if}
  </section>
{/if}

<style>
  section {
    margin-left: auto;
    max-width: 100%;
    display: flex;
    align-items: center;
    gap: 14px;
    min-width: 0;
  }
  div {
    display: grid;
    gap: 5px;
    flex: auto;
    min-width: 0;
    color: var(--text-muted);
    font-size: var(--font-size-sm);
  }
  strong {
    font-weight: 600;
    color: var(--text);
    font-size: var(--font-size-md);
  }
  .error {
    color: var(--danger-text);
  }
  section :global(.btn) {
    flex: none;
  }
  @media (max-width: 640px) {
    section {
      width: 100%;
      flex-wrap: wrap;
    }
    div {
      flex: 1 1 11rem;
    }
  }
</style>
