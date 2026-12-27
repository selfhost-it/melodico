<script lang="ts">
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { can, shuffleTracks } from '../actions/actions';
  import Button from '../components/Button.svelte';
  import Icon from '../components/Icon.svelte';
  import DropdownMenu from '../components/DropdownMenu.svelte';
  import type { MenuItem } from '../components/menu';
  import { toast } from '../components/toast.svelte';
  import { m } from '../paraglide/messages';
  import { appPlayer } from '../player/app';
  import { playlistTracks } from '../player/sources';
  import type { Me } from '../shell/session';
  import AddTracks from './AddTracks.svelte';
  import DeleteDialog from './DeleteDialog.svelte';
  import { change, copyPlaylist, editPlaylist } from './edit';
  import EditDialog from './EditDialog.svelte';
  import { tracksIn } from './page';
  import { markPlayed, type Playlist } from './queries';

  /**
   * The actions of a playlist page: "Riproduci" and "Casuale" for all; for the owner "Aggiungi brani"
   * (manual playlist) or "Modifica regole" (smart playlist), and "Condividi" (with the permission
   * share_playlists); "Salva una copia" of a playlist shared by another user; "Azioni" (rename,
   * delete) for the owner, and cover editing for the owner and admins of shared playlists.
   */
  let {
    playlist,
    me,
    changeCover
  }: { playlist: Playlist; me: Me | undefined; changeCover?: () => void } = $props();

  const editable = $derived(playlist.mine && can(me).contribute);
  const manual = $derived(playlist.kind === 'manual');
  const canShare = $derived(!!me?.permissions.includes('share_playlists'));
  const available = $derived(tracksIn(playlist.tracks));
  let adding = $state(false);
  let editing = $state(false);
  let deleting = $state(false);

  function play() {
    if (appPlayer().play(available)) void markPlayed(playlist.id);
  }

  async function shuffle() {
    const { id, tracks, track_count } = playlist;
    // The page of a long smart playlist holds only its first tracks: the server draws from all of them.
    const whole = tracks.length >= track_count;
    if (await shuffleTracks(whole ? available : playlistTracks(id, true))) void markPlayed(id);
  }

  async function share() {
    const { name } = playlist;
    const shared = !playlist.shared;
    if (await change(() => editPlaylist(playlist.id, { shared }))) {
      toast(shared ? m.playlist_shared_on({ name }) : m.playlist_shared_off({ name }));
    }
  }

  async function copy() {
    const copied = await copyPlaylist(playlist.id);
    if (!copied) return;
    toast(m.playlist_copied({ name: copied.name }));
    await goto(resolve('/(app)/playlists/[id]', { id: String(copied.id) }));
  }

  const menu = $derived.by(() => {
    const items: MenuItem[] = [];
    if (changeCover) items.push({ label: m.cover_change(), icon: 'image', onSelect: changeCover });
    if (editable)
      items.push(
        { label: m.playlist_rename(), icon: 'edit', onSelect: () => (editing = true) },
        { label: m.playlist_delete(), icon: 'trash', onSelect: () => (deleting = true) }
      );
    return items;
  });
</script>

<div class="actions">
  <Button variant="primary" size="lg" icon="play" disabled={!available.length} onclick={play}>
    {m.playlist_play()}
  </Button>
  <Button size="lg" icon="shuffle" disabled={!available.length} onclick={() => void shuffle()}>
    {m.playlist_shuffle()}
  </Button>
  {#if editable && manual}
    <Button size="lg" icon="plus" onclick={() => (adding = true)}>{m.playlist_add_tracks()}</Button>
  {:else if editable}
    <a
      class="btn btn-secondary btn-lg"
      href={resolve('/(app)/playlists/[id]/rules', { id: String(playlist.id) })}
    >
      <Icon name="edit" size={18} />{m.smart_edit_rules()}
    </a>
  {/if}
  {#if editable && canShare}
    <Button size="lg" icon="share" aria-pressed={playlist.shared} onclick={() => void share()}>
      {m.playlist_share()}
    </Button>
  {/if}
  {#if !playlist.mine && can(me).contribute}
    <Button size="lg" icon="plus" onclick={() => void copy()}>{m.playlist_copy()}</Button>
  {/if}
  {#if menu.length}
    <DropdownMenu label={m.playlist_actions()} items={menu} />
  {/if}
</div>

{#if editable}
  {#if manual}<AddTracks bind:open={adding} {playlist} />{/if}
  <EditDialog bind:open={editing} {playlist} />
  <DeleteDialog bind:open={deleting} {playlist} />
{/if}

<style>
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-3);
  }

  .actions :global([aria-pressed='true']) {
    border-color: var(--accent);
    color: var(--accent);
  }
</style>
