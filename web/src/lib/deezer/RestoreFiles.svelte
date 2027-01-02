<script lang="ts">
  import { albumDecisions } from '../settings/storage/issues';
  import { conflictKind } from './conflict';
  import MetadataConflict from './MetadataConflict.svelte';
  import Button from '../components/Button.svelte';
  import Dialog from '../components/Dialog.svelte';
  import { toast } from '../components/toast.svelte';
  import { m } from '../paraglide/messages';
  import { failed, restoreAlbum } from './importing';

  /**
   * "Annulla importazione Deezer", from the menu of an album imported from Deezer (`open`): asks
   * first, then the album and its tracks show the values and the cover of their files again. The
   * files never change.
   */
  let { albumId, open = $bindable(false) }: { albumId: number; open?: boolean } = $props();

  let busy = $state(false);
  let checking = $state(false);
  let blocked = $state<string>();
  $effect(() => {
    blocked = undefined;
    if (!open) return;
    const controller = new AbortController();
    const { signal } = controller;
    checking = true;
    // The restore transaction still checks when the advance check is unavailable.
    void albumDecisions(albumId, signal)
      .then((result) => {
        if (!signal.aborted) blocked = result.items[0]?.kind;
      })
      .catch(() => undefined)
      .finally(() => {
        if (!signal.aborted) checking = false;
      });
    return () => controller.abort();
  });

  async function restore() {
    const id = albumId;
    busy = true;
    try {
      await restoreAlbum(albumId);
      open = false;
      toast(m.deezer_undone());
    } catch (e) {
      const kind = conflictKind(e);
      if (kind && open && id === albumId) blocked = kind;
      else failed(e, { album: id, restore: true });
    } finally {
      busy = false;
    }
  }
</script>

<Dialog
  bind:open
  title={m.deezer_undo_title()}
  description={blocked ? undefined : m.deezer_undo_text()}
  closeLabel={m.close()}
>
  {#if blocked}
    <MetadataConflict
      kind={blocked}
      resume={{ album: albumId, restore: true }}
      close={() => (open = false)}
    />
  {:else}
    <div class="buttons">
      <Button variant="ghost" onclick={() => (open = false)}>{m.cancel()}</Button>
      <Button variant="primary" disabled={busy || checking} onclick={() => void restore()}>
        {m.deezer_undo_confirm()}
      </Button>
    </div>
  {/if}
</Dialog>

<style>
  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: var(--space-2);
  }
</style>
