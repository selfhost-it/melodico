<script lang="ts">
  import { live } from '../../api';
  import Button from '../../components/Button.svelte';
  import ProgressBar from '../../components/ProgressBar.svelte';
  import { m } from '../../paraglide/messages';
  import { scanView } from '../../shell/scan';
  import { scanQuery } from '../../shell/session';
  import { startJob } from '../settings';
  import HealthStatus from './HealthStatus.svelte';

  const scan = scanQuery();
  const view = $derived(scanView(scan.data, live.jobs.scan));
</script>

<div class="scan">
  <div>
    <HealthStatus summary />
    {#if view.running}
      <p class="num">{m.settings_scanning({ percent: view.percent })}</p>
      <ProgressBar value={view.percent} label={m.scan_progress()} />
    {/if}
  </div>
  <Button
    icon="refresh"
    disabled={view.running}
    onclick={() => startJob('/api/library/scan', m.settings_scan_started())}
  >
    {m.settings_scan_now()}
  </Button>
</div>

<style>
  .scan {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2) var(--space-4);
    align-items: center;
    overflow-wrap: anywhere;
  }
  .scan :global(.fill) {
    transition: none;
  }
  p {
    margin: 0;
    color: var(--text-2);
    font-size: var(--font-size-sm);
  }
</style>
