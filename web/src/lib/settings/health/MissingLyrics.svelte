<script lang="ts">
  import { createQuery } from '@tanstack/svelte-query';
  import { untrack } from 'svelte';
  import { api, body, keys, live, queryClient } from '../../api';
  import type { components } from '../../api/schema';
  import Icon from '../../components/Icon.svelte';
  import { formatNumber } from '../../i18n/format';
  import { m } from '../../paraglide/messages';
  import PageState from '../../shell/PageState.svelte';
  import type { AccessChecks } from '../storage/access.svelte';
  import { settingsHref } from '../tabs';
  import { completed, currentJob } from './batch';
  import BatchDialog from './BatchDialog.svelte';
  import BatchProgress from './BatchProgress.svelte';

  let { access }: { access: AccessChecks } = $props();

  let open = $state(false);
  let busy = $state(false);
  let failed = $state(false);
  let starting = $state<number>();
  let stopping = $state<number>();
  let trigger = $state<HTMLButtonElement>();
  let title = $state<HTMLHeadingElement>();

  const countKey = [...keys.health, 'lyrics'];
  const counts = createQuery(() => ({
    queryKey: countKey,
    queryFn: async ({ signal }) =>
      body(await api.GET('/api/admin/lyrics/batch/counts', { signal })),
    gcTime: 0
  }));
  const status = createQuery(() => ({
    queryKey: [...keys.jobs, 'lyrics-batch'],
    queryFn: async ({ signal }) =>
      body(await api.GET('/api/admin/lyrics/batch/status', { signal })),
    // A large confirmed queue may take a moment to appear after the accepted response.
    refetchInterval: (query) => {
      const current = query.state.data?.job;
      if (starting && (!current || current.id < starting)) return 1000;
      return current?.state === 'running' ? 10000 : false;
    },
    gcTime: 0
  }));
  const job = $derived(currentJob(status.data?.job, live.jobs.lyrics_batch));
  const enabled = $derived(status.data?.enabled === true);
  const available = $derived(!job || completed(job));
  const awaitingStart = $derived(!!starting && (!job || job.id < starting));
  const off = $derived(m.batch_off({ link: '@' }).split('@'));

  // A job can finish in another settings tab while this panel is unmounted.
  let last: number | undefined;
  $effect(() => {
    const end = live.ended.lyrics_batch?.id;
    if (end && end !== last) {
      last = end;
      untrack(() => {
        access.read();
        if (end === starting && live.ended.lyrics_batch?.state === 'failed') {
          starting = undefined;
          if (!job || job.id < end) failed = true;
        }
      });
    }
  });

  // Check again may publish cached results without running another job.
  // Read the job's own pending count, independently of other folder issues.
  $effect(() => {
    if (access.music.report) {
      untrack(() => {
        if (job?.counters.pending) void status.refetch();
      });
    }
  });

  async function submit(action: components['schemas']['LyricsBatchRequest'] | 'stop') {
    if (busy) return;
    busy = true;
    failed = false;
    try {
      if (action === 'stop') {
        await api.DELETE('/api/admin/lyrics/batch', { parseAs: 'text' });
        stopping = job?.id;
      } else {
        const result = body(await api.POST('/api/admin/lyrics/batch', { body: action }));
        starting = result.job_id;
      }
    } catch {
      failed = true;
    } finally {
      open = false;
      await status.refetch();
      busy = false;
    }
  }
</script>

<section aria-label={m.batch_title()}>
  <h3 tabindex="-1" bind:this={title}><Icon name="lyrics" size={20} />{m.batch_title()}</h3>
  <PageState
    loading={[counts.isPending, status.isPending].some(Boolean)}
    error={[counts.isError, status.isError].some(Boolean)}
    onretry={() => {
      void counts.refetch();
      void status.refetch();
    }}
  >
    {#if counts.data}
      {@const c = counts.data}
      <div class="columns">
        <div class="num" role="status">
          <p class="summary">
            {m.batch_summary({
              with: formatNumber(c.synced + c.plain),
              instrumental: formatNumber(c.instrumental),
              without: formatNumber(c.missing)
            })}
          </p>
          {#if c.missing}
            <p class="hint">
              {m.batch_split({
                todo: formatNumber(c.todo),
                recent: formatNumber(c.recent),
                untagged: formatNumber(c.untagged)
              })}
            </p>
            {#if c.unavailable}<p class="hint">
                {m.batch_unavailable({ count: formatNumber(c.unavailable) })}
              </p>{/if}
          {/if}
        </div>
        <div class="actions">
          <p>{m.batch_intro()}</p>
          {#if awaitingStart}
            <p role="status">{m.state_loading()}</p>
          {:else}
            {#if job}
              <BatchProgress
                {job}
                {enabled}
                {busy}
                stopping={stopping === job.id}
                onstop={() => submit('stop')}
                onresume={() => job && submit({ confirm: true, resume: job.id })}
              />
            {/if}
            {#if available && c.todo}
              <div>
                <button
                  type="button"
                  class="btn btn-secondary"
                  disabled={!enabled || busy}
                  bind:this={trigger}
                  onclick={() => {
                    failed = false;
                    open = true;
                  }}
                >
                  <Icon name="search" size={18} />{m.batch_open()}
                </button>
              </div>
            {:else if available && !job}
              <p class="hint">{m.batch_none()}</p>
            {/if}
            {#if !enabled && (c.todo || !available)}
              <p class="hint">
                {off[0]}<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- settingsHref resolves the section -->
                <a href={settingsHref('services') + '#lyrics'}>{m.settings_services()}</a>{off[1]}
              </p>
            {/if}
          {/if}
          {#if failed}<p role="alert">{m.batch_failed()}</p>{/if}
        </div>
      </div>
    {/if}
  </PageState>
</section>
<BatchDialog
  bind:open
  {busy}
  enabled={enabled && available}
  returnFocus={() => (trigger && !trigger.disabled ? trigger : title)}
  onreview={(plan) => queryClient.setQueryData(countKey, plan.counts)}
  onstart={(revision) => submit({ confirm: true, revision })}
/>

<style>
  section {
    display: grid;
    gap: var(--space-3);
    padding-top: var(--space-4);
    border-top: 1px solid var(--white-12);
    overflow-wrap: anywhere;
  }
  h3 {
    display: flex;
    align-items: center;
    gap: 10px;
    margin: 0;
    font-size: 16px;
  }
  .columns {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(400px, 100%), 1fr));
    gap: 12px 40px;
  }
  .num,
  .actions {
    display: grid;
    gap: var(--space-3);
    align-content: start;
    min-width: 0;
  }
  .num {
    gap: var(--space-1);
  }
  p {
    margin: 0;
    color: var(--text-2);
  }
  .hint {
    color: var(--text-muted);
    font-size: var(--font-size-sm);
  }
  .summary {
    color: var(--text);
    font-weight: 600;
  }
  [role='alert'] {
    color: var(--danger-text);
  }
  a {
    text-decoration: underline;
    text-underline-offset: 3px;
    font-weight: 600;
    color: var(--text);
  }
</style>
