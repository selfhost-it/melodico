<script lang="ts">
  import { DropdownMenu } from 'bits-ui';
  import type { components } from '../api/schema';
  import Button from '../components/Button.svelte';
  import Dialog from '../components/Dialog.svelte';
  import Icon from '../components/Icon.svelte';
  import TextField from '../components/TextField.svelte';
  import { toast } from '../components/toast.svelte';
  import { formatDuration } from '../i18n/format';
  import { m } from '../paraglide/messages';
  import { addTracks, change, createPlaylist, failed, myNames } from './edit';
  import { freeName, suggestName } from './meta';
  import { playlistsQuery } from './queries';

  type Track = components['schemas']['Track'];

  /**
   * "Aggiungi a playlist" for the tracks selected in a list: a new playlist with them,
   * named from what they share, or one of the manual playlists of the user. `ondone` runs once the
   * tracks are in a playlist: the selection bar ends the selection, as in the design.
   */
  let { tracks, ondone }: { tracks: Track[]; ondone?: () => void } = $props();

  const lists = playlistsQuery();
  const manual = $derived((lists.data ?? []).filter((p) => p.mine && p.kind === 'manual'));
  const summary = $derived(
    `${m.tracks_count({ count: tracks.length })} · ${formatDuration(
      tracks.reduce((s, t) => s + t.duration_ms, 0) / 1000
    )}`
  );
  let naming = $state(false);
  let name = $state('');

  function openForm() {
    name = suggestName(tracks);
    naming = true;
  }

  async function create(event: SubmitEvent) {
    event.preventDefault();
    const chosen = freeName(name.trim() || suggestName(tracks), myNames());
    try {
      await createPlaylist(
        chosen,
        tracks.map((t) => t.id)
      );
    } catch (e) {
      failed(e);
      return;
    }
    naming = false;
    toast(m.playlist_created_with({ name: chosen, count: tracks.length }));
    ondone?.();
  }

  async function add(id: number, playlist: string) {
    const ids = tracks.map((t) => t.id);
    if (await change(() => addTracks(id, ids))) {
      toast(m.playlist_tracks_added({ count: ids.length, name: playlist }));
      ondone?.();
    }
  }
</script>

<DropdownMenu.Root>
  <DropdownMenu.Trigger class="btn btn-ghost" disabled={!tracks.length}>
    <Icon name="playlist-add" size={18} />
    {m.action_add_to_playlist()}
    <Icon name="chevron-down" size={16} />
  </DropdownMenu.Trigger>
  <DropdownMenu.Portal>
    <DropdownMenu.Content class="menu" sideOffset={8} align="start" aria-label={m.selection_menu()}>
      <DropdownMenu.Item class="menu-item" onSelect={openForm}>
        <Icon name="plus" size={18} />
        <span class="menu-text">
          {m.selection_new_playlist()}<span class="menu-hint">{summary}</span>
        </span>
      </DropdownMenu.Item>
      {#if manual.length}
        <DropdownMenu.Separator class="menu-separator" />
        <DropdownMenu.Group>
          <DropdownMenu.GroupHeading class="menu-heading">
            {m.selection_or_add_to()}
          </DropdownMenu.GroupHeading>
          {#each manual as playlist (playlist.id)}
            <DropdownMenu.Item
              class="menu-item"
              onSelect={() => void add(playlist.id, playlist.name)}
            >
              <span class="menu-text">
                {playlist.name}<span class="menu-hint">
                  {m.tracks_count({ count: playlist.track_count })}
                </span>
              </span>
            </DropdownMenu.Item>
          {/each}
        </DropdownMenu.Group>
      {/if}
    </DropdownMenu.Content>
  </DropdownMenu.Portal>
</DropdownMenu.Root>

<Dialog bind:open={naming} title={m.playlist_new()} closeLabel={m.close()}>
  <form class="form" onsubmit={create}>
    <TextField label={m.playlist_name()} bind:value={name} required maxlength={200} />
    <p class="note">{m.selection_will_hold({ summary })}</p>
    <div class="buttons">
      <Button type="submit" variant="primary" disabled={!name.trim()}>
        {m.selection_create()}
      </Button>
    </div>
  </form>
</Dialog>

<style>
  .form {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  .note {
    margin: 0;
    color: var(--text-muted);
    font-size: var(--font-size-md);
  }

  .buttons {
    display: flex;
    justify-content: flex-end;
  }

  :global(.menu-heading) {
    padding: 8px 10px 4px;
    color: var(--text-subtle);
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: var(--tracking-label);
    text-transform: uppercase;
  }
</style>
