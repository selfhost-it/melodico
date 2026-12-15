<script lang="ts">
  import Button from '../../../lib/components/Button.svelte';
  import ContextMenu from '../../../lib/components/ContextMenu.svelte';
  import Dialog from '../../../lib/components/Dialog.svelte';
  import DropdownMenu from '../../../lib/components/DropdownMenu.svelte';
  import type { MenuItem } from '../../../lib/components/menu';
  import Popover from '../../../lib/components/Popover.svelte';
  import { toast } from '../../../lib/components/toast.svelte';
  import Tooltip from '../../../lib/components/Tooltip.svelte';
  import CoverMenu from '../../../lib/playlists/CoverMenu.svelte';

  const items: MenuItem[] = [
    { label: 'Play next', icon: 'next', onSelect: () => toast('Playing next: Undertow') },
    { label: 'Add to queue', icon: 'plus', onSelect: () => toast('Added to the queue: Undertow') },
    { separator: true },
    { label: 'Remove from library', onSelect: () => {}, disabled: true }
  ];
  let dialogOpen = $state(false);
</script>

<section aria-labelledby="overlays">
  <h2 id="overlays">Menus and overlays</h2>
  <div class="row">
    <DropdownMenu label="Track actions" {items} />
    <CoverMenu id={1} kind="upload" />
    <ContextMenu {items}>
      <div class="context-row">
        <button type="button" class="btn btn-ghost">Undertow</button>
        <span>Right click, or Shift+F10 on the button</span>
      </div>
    </ContextMenu>
  </div>
  <div class="row">
    <Dialog bind:open={dialogOpen} title="Create a user" closeLabel="Close">
      {#snippet trigger(props)}
        <button {...props} type="button" class="btn btn-secondary">Open dialog</button>
      {/snippet}
      <p>You tell the new user the password.</p>
      <div class="row end">
        <Button variant="ghost" onclick={() => (dialogOpen = false)}>Cancel</Button>
        <Button
          variant="primary"
          onclick={() => {
            dialogOpen = false;
            toast('User created');
          }}
        >
          Create
        </Button>
      </div>
    </Dialog>
    <Popover label="Scan details">
      {#snippet trigger(props)}
        <button {...props} type="button" class="btn btn-secondary">Open popover</button>
      {/snippet}
      <p class="popover-text">Last scan: today at 09:42. 3 new albums.</p>
    </Popover>
    <Tooltip text="Scan the library now">
      {#snippet trigger(props)}
        <button {...props} type="button" class="btn btn-secondary">Hover or focus me</button>
      {/snippet}
    </Tooltip>
    <Button onclick={() => toast('Added to the queue: Low Tide Choir')}>Show a toast</Button>
  </div>
</section>

<style>
  .context-row {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-2) var(--space-4) var(--space-2) var(--space-2);
    border: 1px dashed var(--white-18);
    border-radius: var(--radius-lg);
    color: var(--text-muted);
  }

  .end {
    justify-content: flex-end;
  }

  .popover-text {
    margin: 0;
    color: var(--text-2);
  }
</style>
