<script lang="ts">
  import { connection, live } from '../api';
  import Icon from '../components/Icon.svelte';
  import { m } from '../paraglide/messages';
  import { startJob } from '../settings/settings';
  import ConfirmRemoval from './ConfirmRemoval.svelte';
  import {
    legacyRefusal,
    scanWarnings,
    warningCounts,
    warningReason,
    type ScanWarning
  } from './scan';
  import { scanQuery, serverQuery } from './session';

  /**
   * The global states above every page: the server has not answered for a while, a library folder
   * looks unmounted (admins), the server runs on plain HTTP. The unmounted folder shows from
   * the event at once, and from the last scan after a reload or while nobody was connected.
   */
  let { admin }: { admin: boolean } = $props();

  /** A stream down this long counts as the server unreachable; shorter drops reconnect unseen. */
  const OFFLINE_AFTER = 10_000;

  const server = serverQuery();
  const scan = scanQuery();
  const warnings = $derived(scanWarnings(scan.data));
  const days = $derived(scan.data?.missing_days);
  let busy = $state(false);
  const disabled = $derived(busy || !!(scan.data?.running || live.jobs.scan));

  async function rescan(warning?: ScanWarning) {
    if (disabled) return;
    busy = true;
    await startJob(
      warning
        ? {
            path:
              warning.library === 'music'
                ? '/api/admin/library/confirm-removal'
                : '/api/admin/audiobooks/confirm-removal',
            jobId: warning.jobId,
            days: warning.library === 'music' ? days : undefined
          }
        : '/api/library/scan',
      m.settings_scan_started()
    );
    busy = false;
  }

  let offline = $state(false);

  $effect(() => {
    if (connection.online) {
      offline = false;
      return;
    }
    const timer = setTimeout(() => (offline = true), OFFLINE_AFTER);
    return () => clearTimeout(timer);
  });
</script>

<div class="banners" role="status">
  {#if offline}
    <p class="banner warning"><Icon name="alert" size={18} />{m.banner_offline()}</p>
  {/if}
  {#if admin}
    {#each warnings as warning (warning.library)}
      <div class="banner warning" role="group" aria-label={warningReason(warning)}>
        <Icon name="alert" size={18} />
        <div class="text">
          <strong>{warningReason(warning)}</strong>
          <span>{warningCounts(warning)}</span>
          <span>{m.scan_stopped()}</span>
        </div>
        <div class="actions">
          <button type="button" class="scan-action" {disabled} onclick={() => rescan()}>
            {m.settings_scan_now()}
          </button>
          {#if warning.refusal.reason !== 'missing' && warning.refusal.missing > 0 && (warning.library === 'audiobooks' || days != null)}
            {#key `${warning.jobId}-${days}`}
              <ConfirmRemoval {warning} {days} {disabled} onconfirm={() => rescan(warning)} />
            {/key}
          {/if}
        </div>
      </div>
    {:else}
      {#if live.unmounted || legacyRefusal(scan.data)}
        <div class="banner warning">
          <Icon name="alert" size={18} /><span class="text">{m.banner_unmounted()}</span>
          <button type="button" class="scan-action" {disabled} onclick={() => rescan()}>
            {m.settings_scan_now()}
          </button>
        </div>
      {/if}
    {/each}
  {/if}
  {#if server.data && !server.data.secure_context}
    <p class="banner"><Icon name="alert" size={18} />{m.banner_insecure()}</p>
  {/if}
</div>

<style>
  .banners {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .banners:not(:empty) {
    margin-bottom: var(--space-6);
  }

  .banner {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    margin: 0;
    padding: var(--space-3) var(--space-4);
    border: 1px solid var(--white-12);
    border-radius: var(--radius-xl);
    background: var(--white-04);
    color: var(--text-2);
    font-size: var(--font-size-md);
  }

  .text {
    display: grid;
    gap: var(--space-1);
    flex: 1 1 min(16rem, calc(100% - 18px - var(--space-3)));
    overflow-wrap: anywhere;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }

  .warning :global(.scan-action:disabled) {
    opacity: 0.6;
    cursor: default;
  }

  .warning :global(.scan-action) {
    min-height: 40px;
    padding: 0 var(--space-3);
    border: 1px solid currentColor;
    border-radius: var(--radius-md);
    background: transparent;
    color: inherit;
    font: inherit;
    font-weight: 600;
    cursor: pointer;
  }

  .warning {
    flex-wrap: wrap;
    border-color: var(--danger-border);
    background: var(--danger-bg);
    color: var(--danger-text);
  }
</style>
