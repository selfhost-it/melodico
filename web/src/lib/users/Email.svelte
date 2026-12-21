<script lang="ts">
  import { api, ApiError } from '../api';
  import Button from '../components/Button.svelte';
  import TextField from '../components/TextField.svelte';
  import { toast } from '../components/toast.svelte';
  import { m } from '../paraglide/messages';
  import Dialog from '../components/Dialog.svelte';
  import { failed, refresh, type User } from './users';

  /**
   * The email of a user not linked to Authentik: the admin sets or corrects it, and the
   * first sign-in with Authentik links the account by it. A user who is not an admin cannot change it.
   */
  let { user }: { user: User } = $props();

  let error = $state<string>();
  let busy = $state(false);
  let open = $state(false);
  let form = $state<HTMLFormElement>();
  let email = $state('');
  $effect(() => {
    if (!open) {
      email = user.email ?? '';
      error = undefined;
    }
  });
  const changed = $derived(email.trim() !== (user.email ?? ''));

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (busy || !changed) return;
    busy = true;
    error = undefined;
    try {
      await api.PUT('/api/admin/users/{id}/email', {
        params: { path: { id: user.id } },
        body: { email: email.trim() || null }
      });
      toast(m.users_email_saved({ name: user.display_name }));
      await refresh();
      open = false;
    } catch (cause) {
      if (cause instanceof ApiError && cause.code === 'invalid_request') {
        error = m.users_email_invalid();
      } else {
        failed(cause, m.users_failed());
      }
    } finally {
      busy = false;
    }
  }
</script>

<Dialog
  bind:open
  title={m.users_email_edit()}
  closeLabel={m.close()}
  initialFocus={() => form?.querySelector('input') ?? undefined}
>
  {#snippet trigger(props)}
    <Button {...props} variant="icon" class="edit-email" icon="edit" label={m.users_email_edit()} />
  {/snippet}
  <form bind:this={form} onsubmit={save} novalidate>
    <TextField
      label={m.setup_email()}
      bind:value={email}
      {error}
      hint={m.users_email_hint()}
      type="email"
      autocomplete="off"
      spellcheck="false"
    />
    <Button type="submit" disabled={!changed || busy}>{m.users_email_save()}</Button>
  </form>
</Dialog>

<style>
  :global(.btn.edit-email) {
    width: 28px;
    min-height: 28px;
    margin-block: -4px;
    vertical-align: middle;
    color: var(--text-muted);
  }
  form {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--space-3);
  }

  form :global(.field) {
    align-self: stretch;
  }
</style>
