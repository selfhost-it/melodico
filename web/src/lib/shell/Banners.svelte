<script lang="ts">
  import { api, connection, live, queryClient } from '../api';
  import Icon from '../components/Icon.svelte';
  import { m } from '../paraglide/messages';
  import { refused } from './scan';
  import { scanKey, scanQuery, serverQuery } from './session';

  /**
   * The global states above every page: the server has not answered for a while, the music folder
   * looks unmounted (admins), the server runs on plain HTTP. The unmounted folder shows from
   * the event at once, and from the last scan after a reload or while nobody was connected.
   */
  let { admin }: { admin: boolean } = $props();

  /** A stream down this long counts as the server unreachable; shorter drops reconnect unseen. */
  const OFFLINE_AFTER = 10_000;

  const server = serverQuery();
  // "Scansiona ora" once the folder is mounted again: the banner goes with the scan that ends well.
  async function rescan() {
    await api.POST('/api/library/scan').catch(() => {});
    await queryClient.invalidateQueries({ queryKey: scanKey });
  }

  const scan = scanQuery();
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
  {#if admin && (live.unmounted || refused(scan.data))}
    <p class="banner warning">
      <Icon name="alert" size={18} /><span class="text">{m.banner_unmounted()}</span>
      <button type="button" class="action" onclick={rescan}>{m.settings_scan_now()}</button>
    </p>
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
    flex: 1;
  }

  .action {
    flex: none;
    min-height: 32px;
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
    border-color: var(--danger-border);
    background: var(--danger-bg);
    color: var(--danger-text);
  }
</style>
