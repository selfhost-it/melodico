<script lang="ts">
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { DropdownMenu } from 'bits-ui';
  import { can } from '../actions/actions';
  import Icon from '../components/Icon.svelte';
  import MenuItems from '../components/MenuItems.svelte';
  import type { MenuItem } from '../components/menu';
  import { m } from '../paraglide/messages';
  import { newPlaylist } from '../playlists/edit';
  import { playlistsQuery } from '../playlists/queries';
  import Logo from './Logo.svelte';
  import NavLink from './NavLink.svelte';
  import ServerCard from './ServerCard.svelte';
  import type { Me } from './session';
  import UserMenu from './UserMenu.svelte';

  /**
   * The sidebar: logo, Home and Radio, the library, the playlists, the server card and
   * the user. `ontoggle` shows the button that collapses it to its icons (232 px to 76 px); the
   * drawer of narrow screens has none.
   */
  let {
    me,
    collapsed = false,
    ontoggle
  }: { me: Me; collapsed?: boolean; ontoggle?: () => void } = $props();

  const has = (library: Me['libraries'][number]) => me.libraries.includes(library);
  // shortcut: audiobooks have no pages yet; turn the link on when they come.
  const audiobooksReady = false;

  // The user's playlists and the shared ones; playlist.changed reloads them.
  const playlists = playlistsQuery(() => has('music'));
  // A listener creates no playlist.
  const contribute = $derived(can(me).contribute);
  // The + of the playlists: a manual playlist or a smart one, as the tiles of the Playlists page.
  const create = $derived<MenuItem[]>([
    {
      label: m.playlists_create(),
      hint: m.playlists_create_hint(),
      icon: 'list',
      onSelect: () => void newPlaylist()
    },
    {
      label: m.playlists_create_smart(),
      hint: m.playlists_create_smart_hint(),
      icon: 'smart',
      onSelect: () => void goto(resolve('/(app)/playlists/new-smart'))
    }
  ]);
</script>

<nav class="sidebar" class:collapsed aria-label={m.nav_label()}>
  <div class="head">
    <a
      class="logo"
      href={resolve('/(app)')}
      aria-label={m.app_name()}
      title={collapsed ? m.nav_home() : undefined}
    >
      <Logo symbol={collapsed} />
    </a>
    {#if ontoggle}
      <button
        type="button"
        class="btn btn-icon toggle"
        aria-label={collapsed ? m.nav_expand() : m.nav_collapse()}
        title={collapsed ? m.nav_expand() : m.nav_collapse()}
        aria-expanded={!collapsed}
        onclick={ontoggle}
      >
        <Icon name={collapsed ? 'panel-open' : 'panel-close'} />
      </button>
    {/if}
  </div>

  <div class="group">
    <NavLink href={resolve('/(app)')} icon="home" label={m.nav_home()} {collapsed} />
    {#if has('radio')}
      <NavLink href={resolve('/(app)/radio')} icon="radio" label={m.nav_radio()} {collapsed} />
    {/if}
  </div>

  {#if has('music')}
    <div class="group">
      <p class="section" class:visually-hidden={collapsed}>{m.nav_library()}</p>
      <NavLink href={resolve('/(app)/albums')} icon="album" label={m.nav_albums()} {collapsed} />
      <NavLink href={resolve('/(app)/artists')} icon="artist" label={m.nav_artists()} {collapsed} />
      <NavLink href={resolve('/(app)/tracks')} icon="track" label={m.nav_tracks()} {collapsed} />
      {#if audiobooksReady && has('audiobooks')}
        <NavLink
          href={resolve('/(app)/audiobooks')}
          icon="audiobook"
          label={m.nav_audiobooks()}
          {collapsed}
        />
      {/if}
      <NavLink
        href={resolve('/(app)/folders/[...path]', { path: '' })}
        icon="folder"
        label={m.nav_folders()}
        {collapsed}
      />
    </div>
  {/if}

  {#if has('music')}
    <div class="group">
      <div class="section-head">
        {#if collapsed}
          <p class="section visually-hidden">{m.nav_playlists()}</p>
        {:else}
          <a class="section head-link" href={resolve('/(app)/playlists')}>{m.nav_playlists()}</a>
        {/if}
        {#if contribute}
          <DropdownMenu.Root>
            <DropdownMenu.Trigger
              class="btn btn-icon new"
              aria-label={m.playlist_new()}
              title={m.playlist_new()}
            >
              <Icon name="plus" size={18} />
            </DropdownMenu.Trigger>
            <DropdownMenu.Portal>
              <DropdownMenu.Content
                class="menu"
                side={collapsed ? 'right' : 'bottom'}
                align="start"
                sideOffset={8}
              >
                <MenuItems items={create} />
              </DropdownMenu.Content>
            </DropdownMenu.Portal>
          </DropdownMenu.Root>
        {/if}
      </div>
      {#each playlists.data ?? [] as playlist (playlist.id)}
        <NavLink
          href={resolve('/(app)/playlists/[id]', { id: String(playlist.id) })}
          icon="list"
          label={playlist.name}
          badge={playlist.kind === 'smart' ? m.playlist_smart() : undefined}
          {collapsed}
        />
      {/each}
    </div>
  {/if}

  <div class="foot">
    <ServerCard {me} {collapsed} />
    <UserMenu {me} {collapsed} />
  </div>
</nav>

<style>
  .sidebar {
    display: flex;
    flex-direction: column;
    gap: 28px;
    box-sizing: border-box;
    width: 232px;
    min-height: 100%;
    padding: 24px 14px;
    border-right: 1px solid var(--white-07);
    background: var(--surface-sidebar);
    transition:
      width 0.3s var(--ease-out),
      padding 0.3s ease;
  }

  .collapsed {
    width: 76px;
    padding-inline: 12px;
  }

  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .collapsed .head {
    flex-direction: column;
    gap: 14px;
  }

  /* 142 px of logo, 8 px of gap and the 44 px button fill the 203 px of the head: no padding. */
  .logo {
    display: flex;
    align-items: center;
  }

  .logo:hover {
    text-decoration: none;
  }

  .toggle {
    flex: none;
    color: var(--text-muted);
  }

  .group {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .section {
    margin: 0 0 8px;
    padding: 0 12px;
    color: var(--text-subtle);
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: var(--tracking-label);
    text-transform: uppercase;
  }

  .section-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0 4px 6px 0;
  }

  .collapsed .section-head {
    justify-content: center;
    padding: 0 0 6px;
  }

  .section-head .section {
    margin: 0;
  }

  .head-link {
    text-decoration: none;
  }

  .head-link:hover {
    color: var(--text);
  }

  /* The + turns to the accent and a quarter, like the + of the creation tiles,
     on hover and while its menu is open. */
  .section-head :global(.new) {
    color: var(--text-3);
  }

  .section-head :global(.new svg) {
    transition: transform 0.3s var(--ease-out);
  }

  .section-head :global(.new:hover),
  .section-head :global(.new[data-state='open']) {
    background: var(--white-08);
    color: var(--accent);
  }

  .section-head :global(.new:hover svg),
  .section-head :global(.new[data-state='open'] svg) {
    transform: rotate(90deg);
  }

  .foot {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin-top: auto;
  }
</style>
