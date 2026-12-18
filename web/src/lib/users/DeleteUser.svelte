<script lang="ts">
  import { api, keys, queryClient } from '../api';
  import Button from '../components/Button.svelte';
  import Dialog from '../components/Dialog.svelte';
  import { toast } from '../components/toast.svelte';
  import { m } from '../paraglide/messages';
  import Panel from './Panel.svelte';
  import { failed, type User } from './users';

  /** "Elimina {name}": what goes with the user, then a confirmation. */
  let { user, ondeleted }: { user: User; ondeleted: () => void } = $props();

  let open = $state(false);
  const name = $derived(user.display_name);

  async function remove() {
    try {
      await api.DELETE('/api/admin/users/{id}', { params: { path: { id: user.id } } });
      open = false;
      toast(m.users_deleted({ name }));
      ondeleted();
    } catch (error) {
      failed(error, m.users_failed());
    }
    // The old panel can still be mounted. Never reload the deleted user's sessions.
    await queryClient.invalidateQueries({ queryKey: keys.userList });
  }
</script>

<Panel title={m.users_delete_title({ name })}>
  <p>{m.users_delete_hint()}</p>
  <Dialog
    bind:open
    title={m.users_delete_confirm({ name })}
    description={m.users_delete_hint()}
    closeLabel={m.close()}
  >
    {#snippet trigger(props)}
      <Button {...props} class="danger">{m.users_delete()}</Button>
    {/snippet}
    {#if user.shared_playlists > 0}
      <p>{m.users_delete_shared({ count: user.shared_playlists })}</p>
    {/if}
    <div class="actions">
      <Button onclick={() => (open = false)}>{m.users_cancel()}</Button>
      <Button variant="primary" class="danger" onclick={remove}>{m.users_delete()}</Button>
    </div>
  </Dialog>
</Panel>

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

  :global(.btn.danger) {
    align-self: flex-start;
    border-color: var(--danger);
    color: var(--danger);
  }

  :global(.btn-primary.danger) {
    background: var(--danger);
    color: var(--on-accent);
  }
</style>
