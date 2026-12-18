<script lang="ts">
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { DropdownMenu } from 'bits-ui';
  import Icon from '../components/Icon.svelte';
  import { m } from '../paraglide/messages';
  import { signOut, type Me } from './session';

  /** The account menu at the bottom of the sidebar. Only admins manage the server. */
  let { me, collapsed = false }: { me: Me; collapsed?: boolean } = $props();

  const roles = { admin: m.role_admin, user: m.role_user, listener: m.role_listener };
  const initial = $derived(me.display_name.trim().charAt(0).toUpperCase() || '?');
</script>

<DropdownMenu.Root>
  <DropdownMenu.Trigger class="user-button" title={collapsed ? me.display_name : undefined}>
    <span class="avatar" aria-hidden="true">{initial}</span>
    <span class={collapsed ? 'visually-hidden' : 'who'}>
      <span class="name">{me.display_name}</span>
      <span class="role">{roles[me.role]()}</span>
    </span>
    {#if !collapsed}<Icon name="chevrons-up-down" size={16} />{/if}
  </DropdownMenu.Trigger>
  <DropdownMenu.Portal>
    <DropdownMenu.Content class="menu user-menu" side="top" align="start" sideOffset={8}>
      <DropdownMenu.Item class="menu-item" onSelect={() => goto(resolve('/(app)/profile'))}>
        <Icon name="user" size={18} />{m.nav_profile()}
      </DropdownMenu.Item>
      {#if me.role === 'admin'}
        <DropdownMenu.Item
          class="menu-item"
          onSelect={() => goto(resolve('/(app)/settings/[...section]', { section: '' }))}
        >
          <Icon name="settings" size={18} />{m.nav_settings()}
        </DropdownMenu.Item>
      {/if}
      <DropdownMenu.Item class="menu-item" onSelect={signOut}>
        <Icon name="sign-out" size={18} />{m.user_sign_out()}
      </DropdownMenu.Item>
    </DropdownMenu.Content>
  </DropdownMenu.Portal>
</DropdownMenu.Root>

<style>
  :global(.user-button) {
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
    width: 240px;
  }

  .avatar {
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
