<script lang="ts">
  import type { Snippet } from 'svelte';
  import Button from '../components/Button.svelte';
  import Dialog from '../components/Dialog.svelte';
  import { m } from '../paraglide/messages';

  /**
   * The button `label`, with the text `children`, that revokes the key of the app `name`: it asks
   * first, since the app then needs a new key.
   */
  let {
    name,
    label,
    onrevoke,
    children
  }: { name: string; label: string; onrevoke: () => void; children: Snippet } = $props();

  let actions = $state<HTMLDivElement>();
  let open = $state(false);
</script>

<Dialog
  bind:open
  initialFocus={() => actions?.querySelector('button') ?? undefined}
  title={m.key_revoke_confirm({ name })}
  description={m.key_revoke_hint()}
  closeLabel={m.close()}
>
  {#snippet trigger(props)}
    <Button {...props} {label}>{@render children()}</Button>
  {/snippet}
  <div class="actions" bind:this={actions}>
    <Button onclick={() => (open = false)}>{m.cancel()}</Button>
    <Button
      variant="primary"
      class="danger"
      onclick={() => {
        open = false;
        onrevoke();
      }}
    >
      {m.key_revoke()}
    </Button>
  </div>
</Dialog>

<style>
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--space-2);
  }

  .actions :global(.danger) {
    background: var(--danger);
  }
</style>
