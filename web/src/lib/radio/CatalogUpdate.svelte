<script lang="ts">
  import { createQuery } from '@tanstack/svelte-query';
  import { live } from '../api';
  import Button from '../components/Button.svelte';
  import ProgressBar from '../components/ProgressBar.svelte';
  import { m } from '../paraglide/messages';
  import { CATALOG_JOB, catalogKey, catalogUpdate, runningUpdate, updateCatalog } from './update';

  /**
   * "Aggiorna ora" of the radio catalog, for the admin: the button, then the progress of
   * the update or why it failed. The stations reload when it ends (api/events.svelte.ts).
   */
  let busy = $state(false);
  // An update that runs already, such as the weekly one, before its next `job.progress`.
  const running = createQuery(() => ({ queryKey: catalogKey, queryFn: runningUpdate }));
  const view = $derived(
    catalogUpdate(live.jobs[CATALOG_JOB], live.ended[CATALOG_JOB], running.data)
  );

  async function start() {
    busy = true;
    await updateCatalog();
    busy = false;
  }
</script>

<div class="update">
  <Button icon="refresh" disabled={busy || view.state === 'running'} onclick={start}>
    {m.radio_update_now()}
  </Button>
  {#if view.state === 'running'}
    <div class="progress">
      <p class="line num">
        <span>
          {m.radio_update_running({ stations: m.radio_stations_web({ count: view.stations }) })}
        </span>
        <span>{view.percent}%</span>
      </p>
      <ProgressBar value={view.percent} label={m.radio_update_progress()} />
    </div>
  {:else if view.state === 'failed'}
    <p class="error" role="alert">{m.radio_update_error()}</p>
  {/if}
</div>

<style>
  .update {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: center;
    gap: var(--space-2) var(--space-4);
  }

  .progress {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    min-width: 14rem;
  }

  .line {
    display: flex;
    justify-content: space-between;
    gap: var(--space-3);
    margin: 0;
    color: var(--text-2);
    font-size: var(--font-size-sm);
  }

  .error {
    max-width: 28rem;
    margin: 0;
    color: var(--danger);
    font-size: var(--font-size-sm);
  }
</style>
