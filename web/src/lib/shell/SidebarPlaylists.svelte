<script lang="ts">
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { page } from '$app/state';
  import { DropdownMenu } from 'bits-ui';
  import { can } from '../actions/actions';
  import Icon from '../components/Icon.svelte';
  import MenuItems from '../components/MenuItems.svelte';
  import type { MenuItem } from '../components/menu';
  import { m } from '../paraglide/messages';
  import { playlistCoverUrl } from '../playlists/cover';
  import { newPlaylist } from '../playlists/edit';
  import { playlistsQuery } from '../playlists/queries';
  import { activeHref } from './nav';
  import NavLink from './NavLink.svelte';
  import type { Me } from './session';

  let { me, collapsed }: { me: Me; collapsed: boolean } = $props();

  // The user's playlists and the shared ones. playlist.changed reloads them.
  const playlists = playlistsQuery();
  const index = resolve('/(app)/playlists');
  const playlistLinks = $derived(
    // Stable sort on a copy: the index keeps the API order, as do ties and unplayed rows.
    [...(playlists.data ?? [])]
      .sort((a, b) => (b.played_at ?? -1) - (a.played_at ?? -1))
      .map((playlist) => ({
        playlist,
        href: resolve('/(app)/playlists/[id]', { id: String(playlist.id) })
      }))
  );
  // A detail page belongs to its row even while loading or if access was revoked.
  const current = $derived(
    activeHref(page.url.pathname, page.params.id ? playlistLinks.map(({ href }) => href) : [index])
  );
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

<div class="divider" class:collapsed aria-hidden="true"></div>
<div class="playlists" class:collapsed>
  <div class="section-head">
    {#if collapsed}
      <span class="visually-hidden">{m.nav_your_playlists()}</span>
    {:else}
      <a
        class="section"
        href={resolve('/(app)/playlists')}
        aria-current={current === index ? 'page' : undefined}
      >
        {m.nav_your_playlists()}
      </a>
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
  <div class="rows">
    {#each playlistLinks as { playlist, href } (playlist.id)}
      <NavLink
        {href}
        current={current === href}
        cover={playlistCoverUrl(playlist, 64)}
        label={playlist.name}
        badge={playlist.kind === 'smart' ? m.playlist_smart() : undefined}
        {collapsed}
      />
    {/each}
  </div>
</div>

<style>
  .divider {
    flex: none;
    height: 1px;
    margin: -6px 12px -10px;
    background: var(--white-10);
  }

  .divider.collapsed {
    margin-inline: 6px;
  }

  .playlists {
    display: flex;
    flex: 1 1 auto;
    flex-direction: column;
    gap: 2px;
    /* Keep room for the header and two rows before the whole column scrolls. */
    min-height: 140px;
  }

  .section-head {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    padding: 0 4px 6px 12px;
  }

  .collapsed .section-head {
    justify-content: center;
    padding: 0 0 6px;
  }

  .section {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--text-subtle);
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: var(--tracking-label);
    text-transform: uppercase;
    text-decoration: none;
  }

  .section:hover {
    color: var(--text);
  }

  .section[aria-current] {
    padding: 4px 8px;
    margin-left: -8px;
    border-radius: var(--radius-md);
    background: var(--white-08);
    color: var(--text-strong);
    font-weight: 700;
  }

  .section[aria-current]::after {
    content: '';
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--accent);
  }

  .rows {
    display: flex;
    flex: 1 1 auto;
    flex-direction: column;
    gap: 2px;
    min-height: 88px;
    overflow-y: auto;
    margin: -4px;
    padding: 4px;
    scrollbar-width: thin;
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
</style>
