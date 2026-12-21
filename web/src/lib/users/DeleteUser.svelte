<script lang="ts">
  import { api, keys, queryClient } from '../api';
  import Button from '../components/Button.svelte';
  import Dialog from '../components/Dialog.svelte';
  import { toast } from '../components/toast.svelte';
  import { m } from '../paraglide/messages';
  import { failed, type User } from './users';

  /** "Elimina {name}": what goes with the user, then a confirmation. */
  let { user, ondeleted }: { user: User; ondeleted: () => void } = $props();

  let actions = $state<HTMLDivElement>();
  let busy = $state(false);
  let open = $state(false);
  const name = $derived(user.display_name);

  async function remove() {
    busy = true;
    try {
      await api.DELETE('/api/admin/users/{id}', { params: { path: { id: user.id } } });
      open = false;
      toast(m.users_deleted({ name }));
      ondeleted();
    } catch (error) {
      failed(error, m.users_failed());
    }
    busy = false;
    // The old panel can still be mounted. Never reload the deleted user's sessions.
    await queryClient.invalidateQueries({ queryKey: keys.userList });
  }
</script>

<Dialog
  bind:open
  initialFocus={() => actions?.querySelector('button') ?? undefined}
  title={m.users_delete_confirm({ name })}
  description={m.users_delete_hint()}
  closeLabel={m.close()}
>
  {#snippet trigger(props)}
    <Button {...props} class="delete-user" icon="trash">{m.users_delete_title({ name })}</Button>
  {/snippet}
  {#if user.shared_playlists > 0}
    <p>{m.users_delete_shared({ count: user.shared_playlists })}</p>
  {/if}
  <div class="actions" bind:this={actions}>
    <Button onclick={() => (open = false)}>{m.users_cancel()}</Button>
    <Button variant="primary" disabled={busy} class="delete-user" onclick={remove}>
      {m.users_delete()}
    </Button>
  </div>
</Dialog>

<style>
  p {
    margin: 0;
    color: var(--text-muted);
    font-size: var(--font-size-sm);
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--space-2);
  }

  :global(.btn.delete-user) {
    color: var(--danger-text);
    border-color: var(--danger-border);
  }
  :global(.btn-primary.delete-user) {
    background: var(--danger);
    color: var(--on-accent);
  }
  .actions :global(.btn) {
    padding-inline: 12px;
  }
</style>
