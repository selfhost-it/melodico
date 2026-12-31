<script lang="ts">
  import { diagnostics } from '../diagnostics/session.svelte';
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { page } from '$app/state';
  import { connection, live } from '../api';
  import { DropdownMenu } from 'bits-ui';
  import Icon from '../components/Icon.svelte';
  import { m } from '../paraglide/messages';
  import { countLabel, issueCounts } from '../settings/storage/issues';
  import { settingsRoute } from '../settings/tabs';
  import { scanView, serverLine } from './scan';
  import { scanQuery, signOut, type Me } from './session';

  /** The account menu at the bottom of the sidebar. Only admins manage the server. */
  let { me, collapsed = false }: { me: Me; collapsed?: boolean } = $props();

  const roles = { admin: m.role_admin, user: m.role_user, listener: m.role_listener };
  const initial = $derived(me.display_name.trim().charAt(0).toUpperCase() || '?');
  const statusId = $props.id();
  const scan = scanQuery();
  const issues = issueCounts(() => me);
  const pending = $derived(me.role === 'admin' ? (issues.data?.open ?? 0) : 0);
  const tab = $derived(
    page.route.id === '/(app)/settings/[...section]'
      ? settingsRoute(page.params.section ?? '', me.role === 'admin').tab
      : undefined
  );

  function openLibrary() {
    const link = resolve('/(app)/settings/[...section]', { section: 'library' });
    // eslint-disable-next-line svelte/no-navigation-without-resolve -- link resolves the settings section before appending the anchor
    return goto(pending ? link + '#sync-problems' : link);
  }

  function openPreferences() {
    return goto(resolve('/(app)/settings/[...section]', { section: 'preferences' }));
  }
</script>

<DropdownMenu.Root>
  <DropdownMenu.Trigger class="user-button" title={collapsed ? me.display_name : undefined}>
    <span class="avatar" aria-hidden="true">
      {initial}
      {#if collapsed && pending}<span class="dot"></span>{/if}
    </span>
    <span class={collapsed ? 'visually-hidden' : 'who'}>
      <span class="account-name">
        <span class="name">{me.display_name}</span>
        {#if pending}
          {#if !collapsed}<span class="dot" aria-hidden="true"></span>{/if}
          <span class="visually-hidden">{m.sync_dot()}</span>
        {/if}
      </span>
      <span class="role">{roles[me.role]()}</span>
    </span>
    {#if !collapsed}<Icon name="chevrons-up-down" size={16} />{/if}
  </DropdownMenu.Trigger>
  <DropdownMenu.Portal>
    <DropdownMenu.Content
      class="menu user-menu"
      onCloseAutoFocus={(event) => {
        if (diagnostics.open) event.preventDefault();
      }}
      side="top"
      align="start"
      sideOffset={8}
      aria-label={me.display_name}
      aria-describedby={me.role === 'admin' ? statusId : undefined}
    >
      <div class="identity">
        <span class="name">{me.display_name}</span>
        <span class="role">{roles[me.role]()}</span>
        {#if me.role === 'admin'}
          <span class="status" id={statusId}>
            <span class="light" class:offline={!connection.online} aria-hidden="true"></span>
            <span>{serverLine(connection.online, scanView(scan.data, live.jobs.scan))}</span>
          </span>
        {/if}
      </div>
      <DropdownMenu.Separator class="menu-separator" />
      <DropdownMenu.Item class="menu-item" onSelect={openPreferences}>
        <Icon name="user" size={18} />{m.nav_profile()}
      </DropdownMenu.Item>
      <DropdownMenu.Item
        class="menu-item"
        aria-current={tab === 'preferences' ? 'page' : undefined}
        onSelect={openPreferences}
      >
        <Icon name="sliders" size={18} />{m.nav_preferences()}
      </DropdownMenu.Item>
      <DropdownMenu.Item class="menu-item" onSelect={() => (diagnostics.open = true)}>
        <Icon name="activity" size={18} />{m.diagnostics_title()}
      </DropdownMenu.Item>
      {#if me.role === 'admin'}
        <DropdownMenu.Separator class="menu-separator" />
        <DropdownMenu.Group>
          <DropdownMenu.GroupHeading class="admin-label">{m.nav_admin()}</DropdownMenu.GroupHeading>
          <DropdownMenu.Item
            class="menu-item"
            aria-current={tab && tab !== 'preferences' ? 'page' : undefined}
            onSelect={openLibrary}
          >
            <Icon name="settings" size={18} />
            <span class="server-item">
              {m.nav_server_settings()}
              {#if pending}<small>{countLabel(pending)}</small>{/if}
            </span>
            {#if pending}<span class="dot" aria-hidden="true"></span>{/if}
          </DropdownMenu.Item>
        </DropdownMenu.Group>
      {/if}
      <DropdownMenu.Separator class="menu-separator" />
      <DropdownMenu.Item class="menu-item" onSelect={signOut}>
        <Icon name="sign-out" size={18} />{m.user_sign_out()}
      </DropdownMenu.Item>
    </DropdownMenu.Content>
  </DropdownMenu.Portal>
</DropdownMenu.Root>

<style>
  :global(.user-button) {
    flex: none;
    margin-top: auto;
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    min-height: var(--control-height-lg);
    padding: 8px;
    border: 0;
    border-radius: var(--radius-xl);
    background: transparent;
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  :global(.user-button:hover),
  :global(.user-button[data-state='open']) {
    background: var(--white-07);
  }

  :global(.collapsed .user-button) {
    justify-content: center;
    padding-inline: 0;
  }

  :global(.user-menu) {
    width: 260px;
  }

  :global(.user-menu .menu-item) {
    box-sizing: border-box;
  }

  :global(.user-menu .admin-label) {
    padding: 6px 10px 2px;
    color: var(--text-subtle);
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: var(--tracking-label);
    text-transform: uppercase;
  }

  .identity {
    display: flex;
    flex-direction: column;
    padding: 8px 10px 10px;
    color: var(--text);
  }

  .status {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 8px;
    color: var(--text-muted);
    font-size: var(--font-size-sm);
  }

  .light {
    flex: 0 0 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--success);
  }

  .light.offline {
    background: var(--danger);
  }

  .account-name {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .dot {
    display: block;
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--danger);
  }
  .avatar .dot {
    position: absolute;
    right: 0;
    top: 0;
    box-shadow: 0 0 0 2px var(--surface-sidebar);
  }
  .server-item {
    flex: 1;
    min-width: 0;
    white-space: normal;
    overflow-wrap: anywhere;
  }
  small {
    display: block;
    font-size: var(--font-size-sm);
    font-weight: 400;
    color: var(--text-muted);
  }
  .avatar {
    position: relative;
    display: grid;
    flex: 0 0 36px;
    height: 36px;
    place-items: center;
    border-radius: 50%;
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 700;
  }

  .who {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }

  .name {
    overflow: hidden;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .role {
    color: var(--text-muted);
    font-size: var(--font-size-sm);
  }
</style>
