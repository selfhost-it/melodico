<script lang="ts">
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { keys, queryClient } from '../api';
  import Button from '../components/Button.svelte';
  import Dialog from '../components/Dialog.svelte';
  import { toast } from '../components/toast.svelte';
  import { m } from '../paraglide/messages';
  import { deletePlaylist, failed } from './edit';

  /** "Elimina": asks first, then deletes the playlist and goes back to the list. */
  let {
    open = $bindable(false),
    playlist
  }: { open?: boolean; playlist: { id: number; name: string } } = $props();

  async function remove() {
    const { id, name } = playlist;
    try {
      await deletePlaylist(id);
    } catch (e) {
      failed(e);
      return;
    }
    open = false;
    // Away from the page first, so that the reload does not find it gone.
    await goto(resolve('/(app)/playlists'));
    toast(m.playlist_deleted({ name }));
    await queryClient.invalidateQueries({ queryKey: keys.playlists });
  }
</script>

<Dialog
  bind:open
  title={m.playlist_delete_title({ name: playlist.name })}
  description={m.playlist_delete_text()}
  closeLabel={m.close()}
>
  <div class="buttons">
    <Button variant="ghost" onclick={() => (open = false)}>{m.cancel()}</Button>
    <Button variant="primary" onclick={() => void remove()}>{m.playlist_delete()}</Button>
  </div>
</Dialog>

<style>
  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: var(--space-2);
  }
</style>
