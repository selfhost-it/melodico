<script lang="ts">
  import Button from '../../components/Button.svelte';
  import ProgressBar from '../../components/ProgressBar.svelte';
  import { formatDayTime, formatNumber } from '../../i18n/format';
  import { m } from '../../paraglide/messages';
  import { getLocale } from '../../paraglide/runtime';
  import { settingsHref } from '../tabs';
  import { completed, progressLabel, type Job } from './batch';

  let {
    job,
    enabled,
    busy,
    stopping,
    onstop,
    onresume
  }: {
    job: Job;
    enabled: boolean;
    busy: boolean;
    stopping: boolean;
    onstop: () => void;
    onresume: () => void;
  } = $props();
  const running = $derived(job.state === 'running');
  const label = $derived(progressLabel(job, enabled));
  const c = $derived(job.counters);
  function time(ms: number) {
    const date = new Date(ms);
    return date.toDateString() === new Date().toDateString()
      ? date.toLocaleTimeString(getLocale(), { timeStyle: 'short' })
      : formatDayTime(date);
  }
</script>

<div class="job">
  <div class="num" role="status">
    <strong>{label}</strong>
    {#if !completed(job)}
      <ProgressBar value={c.done} max={c.total} {label} />
    {/if}
    <p>
      {m.batch_counts({
        found: formatNumber(c.synced + c.plain),
        instrumental: formatNumber(c.instrumental),
        none: formatNumber(c.missing)
      })}
    </p>
    {#if c.unusable}<p>{m.batch_unusable({ count: formatNumber(c.unusable) })}</p>{/if}
    {#if c.kept}<p>{m.batch_kept({ count: formatNumber(c.kept) })}</p>{/if}
    {#if c.skipped}<p>{m.batch_skipped({ count: formatNumber(c.skipped) })}</p>{/if}
    {#if c.pending}<p>{m.batch_waiting({ count: formatNumber(c.pending) })}</p>{/if}
    {#if running}
      <p>
        {stopping
          ? m.batch_stopping()
          : c.retry_at
            ? m.batch_slow({ time: time(c.retry_at) })
            : m.batch_background()}
      </p>
    {:else if !completed(job) && enabled}
      {#if job.error === 'Could not save lyrics progress'}<p>{m.batch_saving_error()}</p>{/if}
      <p>{m.batch_stopped_hint()}</p>
    {/if}
  </div>
  {#if running}
    <Button disabled={busy || stopping} onclick={onstop}>{m.batch_stop()}</Button>
  {:else if !completed(job)}
    <Button disabled={busy || !enabled} onclick={onresume}>{m.batch_resume()}</Button>
  {:else if c.pending}
    <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- settingsHref resolves the section -->
    <a class="btn btn-secondary" href={settingsHref('library') + '#sync-problems'}>
      {m.storage_details()}
    </a>
  {/if}
</div>

<style>
  .job {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--space-3);
    border-radius: var(--radius-lg);
    background: var(--white-06);
    padding: var(--space-3);
  }
  .num {
    flex: 1 1 230px;
    display: grid;
    gap: var(--space-2);
    font-size: var(--font-size-sm);
    min-width: 0;
  }
  strong {
    color: var(--text);
  }
  p {
    margin: 0;
    color: var(--text-2);
  }
  a {
    text-decoration: none;
  }
</style>
