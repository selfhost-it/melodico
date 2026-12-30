<script lang="ts">
  import { live } from '../../api';
  import Button from '../../components/Button.svelte';
  import { m } from '../../paraglide/messages';
  import { lastScan, scanWarnings, warningReason } from '../../shell/scan';
  import { scanQuery } from '../../shell/session';

  let { summary = false }: { summary?: boolean } = $props();
  const scan = scanQuery();
  // A later probe can retire an alert, but only another full scan replaces the result.
  const history = $derived(summary ? scanWarnings(scan.data, false) : []);
  const warnings = $derived(
    scanWarnings(scan.data).filter((item) =>
      summary
        ? !history.some((old) => old.library === item.library && old.jobId === item.jobId)
        : item.library === 'music'
    )
  );
</script>

<div class="status">
  {#if scan.isError}
    <span role="alert">{m.health_status_unavailable()}</span>
    <Button variant="ghost" icon="refresh" onclick={() => scan.refetch()}>{m.state_retry()}</Button>
  {:else if scan.data}
    <p>
      {lastScan(scan.data)}{#each history as warning (warning.library)}
        <br /><span>{warningReason(warning)}</span>
      {/each}
    </p>
    {#each warnings as warning (warning.library)}
      <p class="warning">
        <span>
          {summary
            ? m.health_active_warning({ reason: warningReason(warning) })
            : warningReason(warning)}
        </span>{#if warning.library === 'music'}. {m.health_protected()}{/if}
      </p>
    {/each}
    {#if scan.data.running || live.jobs.scan}
      <p>{scan.data.running?.partial ? m.health_partial_running() : m.scan_running()}</p>
    {:else if scan.data.last?.partial}
      <p>
        {scan.data.last.state === 'cancelled'
          ? m.health_partial_cancelled()
          : scan.data.last.state === 'failed'
            ? m.health_partial_failed()
            : m.health_partial()}
      </p>
    {/if}
  {:else}
    {m.state_loading()}
  {/if}
</div>

<style>
  .status {
    color: var(--text-muted);
    font-size: var(--font-size-md);
  }
  p {
    margin: 0;
  }
  .warning {
    color: var(--text);
  }
</style>
