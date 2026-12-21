<script lang="ts">
  import { afterNavigate } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { page } from '$app/state';
  import { onMount } from 'svelte';
  import Icon from '../components/Icon.svelte';
  import { m } from '../paraglide/messages';
  import Logo from './Logo.svelte';
  import { activeHref, saveOpenGroups, type NavGroupKey, type OpenGroups } from './nav';
  import NavGroup from './NavGroup.svelte';
  import NavLink from './NavLink.svelte';
  import type { Me } from './session';
  import SidebarPlaylists from './SidebarPlaylists.svelte';
  import UserMenu from './UserMenu.svelte';

  /**
   * The sidebar: logo, Home and Radio, the library, the playlists and
   * the user. `ontoggle` shows the button that collapses it to its icons (232 px to 76 px); the
   * drawer of narrow screens has none.
   */
  let {
    me,
    open = $bindable(),
    collapsed = false,
    ontoggle
  }: { me: Me; open: OpenGroups; collapsed?: boolean; ontoggle?: () => void } = $props();

  const has = (library: Me['libraries'][number]) => me.libraries.includes(library);

  const home = resolve('/(app)');
  const radio = resolve('/(app)/radio');
  const groups = $derived([
    {
      key: 'music',
      label: m.nav_music(),
      icon: 'track',
      items: [
        { href: resolve('/(app)/albums'), icon: 'album', label: m.nav_albums() },
        { href: resolve('/(app)/artists'), icon: 'artist', label: m.nav_artists() },
        { href: resolve('/(app)/tracks'), icon: 'track', label: m.nav_tracks() }
      ]
    },
    {
      key: 'audiobooks',
      label: m.nav_audiobooks(),
      icon: 'audiobook',
      items: [
        { href: resolve('/(app)/audiobooks'), icon: 'audiobook', label: m.nav_books() },
        { href: resolve('/(app)/authors'), icon: 'user', label: m.nav_authors() }
      ]
    }
  ] as const);
  const visible = $derived(groups.filter((group) => has(group.key)));
  const hrefs = $derived([
    home,
    radio,
    ...visible.flatMap((group) => group.items.map((item) => item.href))
  ]);
  const current = $derived(activeHref(page.url.pathname, hrefs));

  function toggle(key: NavGroupKey) {
    open = { ...open, [key]: !open[key] };
    saveOpenGroups(me.id, open);
  }

  // Only the persistent sidebar follows navigation. The drawer mounts on every
  // opening and must keep the user's choice until the next navigation.
  function revealCurrentGroup() {
    if (!ontoggle) return;
    const group = visible.find(({ items }) => items.some(({ href }) => href === current));
    if (group && !open[group.key]) toggle(group.key);
  }

  // The account can finish loading after the initial navigation.
  onMount(revealCurrentGroup);
  afterNavigate(revealCurrentGroup);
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
    <NavLink href={home} icon="home" label={m.nav_home()} current={current === home} {collapsed} />
    {#if has('radio')}
      <NavLink
        href={radio}
        icon="radio"
        label={m.nav_radio()}
        current={current === radio}
        {collapsed}
      />
    {/if}
    {#each visible as group (group.key)}
      <NavGroup
        label={group.label}
        icon={group.icon}
        items={group.items}
        {current}
        open={open[group.key]}
        ontoggle={() => toggle(group.key)}
        {collapsed}
      />
    {/each}
  </div>

  {#if has('music')}
    <SidebarPlaylists {me} {collapsed} />
  {/if}

  <UserMenu {me} {collapsed} />
</nav>

<style>
  .sidebar {
    display: flex;
    flex-direction: column;
    gap: 28px;
    box-sizing: border-box;
    width: 232px;
    min-width: 0;
    /* On short screens scroll inside the painted panel, including in the drawer. */
    height: 100dvh;
    overflow-y: auto;
    scrollbar-width: thin;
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

  .head,
  .group {
    flex: none;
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
</style>
