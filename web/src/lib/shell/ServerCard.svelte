<script lang="ts">
  import { resolve } from '$app/paths';
  import { api, connection, live, queryClient } from '../api';
  import Icon from '../components/Icon.svelte';
  import ProgressBar from '../components/ProgressBar.svelte';
  import { m } from '../paraglide/messages';
  import { lastScan, scanView } from './scan';
  import { scanKey, scanQuery, type Me } from './session';

  /**
   * The card at the bottom of the sidebar: whether the server answers, the scan of the library
   * (the last one, or the one running with its progress) and the settings for an admin.
   */
  let { me, collapsed = false }: { me: Me; collapsed?: boolean } = $props();

  const scan = scanQuery();
  const view = $derived(scanView(scan.data, live.jobs.scan));
  const canScan = $derived(me.permissions.includes('start_scan'));

  async function start() {
    await api.POST('/api/library/scan').catch(() => {});
    await queryClient.invalidateQueries({ queryKey: scanKey });
  }

  async function stop() {
    await api.DELETE('/api/library/scan').catch(() => {});
    await queryClient.invalidateQueries({ queryKey: scanKey });
  }
</script>

<div class="card" class:collapsed>
  <p
    class="status"
    title={collapsed ? (connection.online ? m.server_online() : m.server_offline()) : undefined}
  >
    <span class="light" class:off={!connection.online} aria-hidden="true"></span>
    <span class={collapsed ? 'visually-hidden' : undefined}>
      {connection.online ? m.server_online() : m.server_offline()}
    </span>
  </p>
  {#if !collapsed}
    {#if view.running}
      <div class="scanning">
        <p class="line num">
          <span>{m.scan_running()}</span><span>{view.percent}%</span>
        </p>
        <ProgressBar value={view.percent} label={m.scan_progress()} />
        <div class="row">
          <p class="small">{m.scan_new_albums({ count: view.albumsAdded })}</p>
          {#if canScan}
            <button type="button" class="stop" onclick={stop}>{m.scan_stop()}</button>
          {/if}
        </div>
      </div>
    {:else}
      <div class="row">
        <p class="small">
          {lastScan(view)}
        </p>
        {#if canScan}
          <button
            type="button"
            class="btn btn-icon scan"
            aria-label={m.scan_now()}
            title={m.scan_now()}
            onclick={start}
          >
            <Icon name="refresh" size={16} />
          </button>
        {/if}
      </div>
    {/if}
    {#if me.role === 'admin'}
      <a class="settings" href={resolve('/(app)/settings/[...section]', { section: '' })}>
        <Icon name="settings" size={16} />{m.nav_settings()}
      </a>
    {/if}
  {/if}
</div>

<style>
  .card {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 14px;
    border: 1px solid var(--white-07);
    border-radius: var(--radius-2xl);
    background: var(--white-04);
  }

  .collapsed {
    align-items: center;
    padding: 12px;
  }

  p {
    margin: 0;
  }

  .status {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: var(--font-size-md);
    font-weight: 600;
  }

  .light {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--success);
  }

  .light.off {
    background: var(--danger);
  }

  .scanning {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .line {
    display: flex;
    justify-content: space-between;
    color: var(--text-2);
    font-size: var(--font-size-sm);
  }

  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .small {
    color: var(--text-muted);
    font-size: var(--font-size-sm);
  }

  .scan {
    flex: none;
    margin: -10px -10px -10px 0;
    color: var(--text-3);
  }

  .stop {
    min-height: 32px;
    margin-right: -10px;
    padding: 0 10px;
    border: 0;
    border-radius: var(--radius-md);
    background: transparent;
    color: var(--text-3);
    font: inherit;
    font-size: var(--font-size-sm);
    font-weight: 600;
    cursor: pointer;
  }

  .stop:hover {
    background: var(--white-07);
  }

  .settings {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--text-3);
    font-size: var(--font-size-md);
  }
</style>
