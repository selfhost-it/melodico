<script lang="ts">
  import { live } from '../../api';
  import Button from '../../components/Button.svelte';
  import { m } from '../../paraglide/messages';
  import { lastScan, scanWarnings, warningReason } from '../../shell/scan';
  import { scanQuery } from '../../shell/session';

  const scan = scanQuery();
  const stopped = $derived(scanWarnings(scan.data).find((item) => item.library === 'music'));
</script>

<div class="status">
  {#if scan.isError}
    <span role="alert">{m.health_status_unavailable()}</span>
    <Button variant="ghost" icon="refresh" onclick={() => scan.refetch()}>{m.state_retry()}</Button>
  {:else if scan.data}
    <p>{lastScan(scan.data)}</p>
    {#if stopped}
      <p class="warning">{warningReason(stopped)}. {m.health_protected()}</p>
    {/if}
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
