<script lang="ts">
  import { untrack } from 'svelte';
  import Button from '../components/Button.svelte';
  import Dialog from '../components/Dialog.svelte';
  import TextField from '../components/TextField.svelte';
  import { m } from '../paraglide/messages';
  import { change, editPlaylist } from './edit';

  /** "Rinomina": the name and the description of a playlist of the user. */
  let {
    open = $bindable(false),
    playlist
  }: { open?: boolean; playlist: { id: number; name: string; description?: string | null } } =
    $props();

  let name = $state('');
  let description = $state('');

  // Each opening starts from the playlist as it is; a reload while open keeps what the user typed.
  $effect(() => {
    if (!open) return;
    untrack(() => {
      name = playlist.name;
      description = playlist.description ?? '';
    });
  });

  async function save(event: SubmitEvent) {
    event.preventDefault();
    const body = { name: name.trim(), description: description.trim() };
    if (await change(() => editPlaylist(playlist.id, body))) open = false;
  }
</script>

<Dialog bind:open title={m.playlist_rename()} closeLabel={m.close()}>
  <form class="form" onsubmit={save}>
    <TextField label={m.playlist_name()} bind:value={name} required maxlength={200} />
    <TextField label={m.playlist_description()} bind:value={description} maxlength={2000} />
    <div class="buttons">
      <Button variant="ghost" onclick={() => (open = false)}>{m.cancel()}</Button>
      <Button type="submit" variant="primary" disabled={!name.trim()}>{m.save()}</Button>
    </div>
  </form>
</Dialog>

<style>
  .form {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: var(--space-2);
  }
</style>
