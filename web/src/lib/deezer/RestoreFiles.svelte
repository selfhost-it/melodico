<script lang="ts">
  import Button from '../components/Button.svelte';
  import Dialog from '../components/Dialog.svelte';
  import { toast } from '../components/toast.svelte';
  import { m } from '../paraglide/messages';
  import { failed, restoreAlbum } from './importing';

  /**
   * "Ripristina dai file" on the page of an album imported from Deezer: asks first, then the
   * album and its tracks show the values and the cover of their files again. The files never change.
   */
  let { albumId, size = 'md' }: { albumId: number; size?: 'md' | 'lg' } = $props();

  let open = $state(false);
  let busy = $state(false);

  async function restore() {
    busy = true;
    try {
      await restoreAlbum(albumId);
      open = false;
      toast(m.deezer_restored());
    } catch (e) {
      failed(e);
    } finally {
      busy = false;
    }
  }
</script>

<Dialog
  bind:open
  title={m.deezer_restore_title()}
  description={m.deezer_restore_text()}
  closeLabel={m.close()}
>
  {#snippet trigger(props)}
    <Button {...props} {size} icon="reset">{m.deezer_restore()}</Button>
  {/snippet}
  <div class="buttons">
    <Button variant="ghost" onclick={() => (open = false)}>{m.cancel()}</Button>
    <Button variant="primary" disabled={busy} onclick={() => void restore()}>
      {m.deezer_restore_confirm()}
    </Button>
  </div>
</Dialog>

<style>
  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: var(--space-2);
  }
</style>
