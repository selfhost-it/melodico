<script lang="ts">
  import type { Snippet } from 'svelte';
  import { connection } from '../api';
  import Icon from '../components/Icon.svelte';
  import { m } from '../paraglide/messages';
  import Page from '../shell/Page.svelte';
  import { serverQuery } from '../shell/session';
  import ServerDetails from './ServerDetails.svelte';

  let { admin, children }: { admin: boolean; children: Snippet } = $props();
  const server = serverQuery();
  let open = $state(false);
</script>

<Page title={m.nav_settings()}>
  <header>
    <div class="summary">
      <p>
        <strong class:online={connection.online}>
          {connection.online ? m.server_online() : m.server_offline()}
        </strong>
        <span>{server.data?.public_url ?? m.settings_no_address()}</span>
        {#if server.data}<span>{m.login_version({ version: server.data.version })}</span>{/if}
      </p>
      {#if admin}
        <button
          type="button"
          aria-expanded={open}
          aria-controls="settings-server-details"
          onclick={() => (open = !open)}
        >
          {m.settings_details()}<Icon name={open ? 'chevron-up' : 'chevron-down'} size={16} />
        </button>
      {/if}
    </div>
    {#if admin}
      <div id="settings-server-details" hidden={!open}>
        {#if open && server.data?.admin}<ServerDetails info={server.data} />{/if}
      </div>
    {/if}
  </header>
  {@render children()}
</Page>

<style>
  header {
    margin: -16px 0 24px;
  }
  @media (min-width: 900px) {
    header:has(button) {
      margin-top: calc(-1 * var(--space-6));
    }
  }
  .summary,
  p,
  button,
  strong {
    display: flex;
    align-items: center;
  }
  .summary {
    flex-wrap: wrap;
    justify-content: space-between;
    gap: 12px 24px;
  }
  p {
    flex-wrap: wrap;
    gap: 6px 10px;
    margin: 0;
    color: var(--text-2);
    font-size: var(--font-size-lg);
    overflow-wrap: anywhere;
  }
  strong {
    gap: 8px;
    font-weight: 600;
    color: var(--text);
  }
  strong::before {
    content: '';
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--text-muted);
  }
  .online::before {
    background: var(--success);
    box-shadow: 0 0 0 4px color-mix(in srgb, var(--success) 15%, transparent);
  }
  span::before {
    content: '·';
    color: var(--text-subtle);
    margin-right: 10px;
  }
  button {
    gap: 8px;
    min-height: 40px;
    padding: 0 16px;
    border: 1px solid var(--white-18);
    border-radius: var(--radius-full);
    background: var(--white-06);
    color: var(--text);
    font: inherit;
    font-size: var(--font-size-md);
    font-weight: 600;
    cursor: pointer;
  }
  button:hover {
    background: var(--white-12);
  }
</style>
