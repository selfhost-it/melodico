<script lang="ts">
  import { untrack } from 'svelte';
  import { api, ApiError } from '../api';
  import Button from '../components/Button.svelte';
  import TextField from '../components/TextField.svelte';
  import { toast } from '../components/toast.svelte';
  import { m } from '../paraglide/messages';
  import Panel from './Panel.svelte';
  import { failed, refresh, type User } from './users';

  /**
   * The email of a user not linked to Authentik: the admin sets or corrects it, and the
   * first sign-in with Authentik links the account by it. A user who is not an admin cannot change it.
   */
  let { user }: { user: User } = $props();

  let email = $state(untrack(() => user.email ?? ''));
  let error = $state<string>();
  const changed = $derived(email.trim() !== (user.email ?? ''));

  async function save(event: SubmitEvent) {
    event.preventDefault();
    error = undefined;
    try {
      await api.PUT('/api/admin/users/{id}/email', {
        params: { path: { id: user.id } },
        body: { email: email.trim() || null }
      });
      toast(m.users_email_saved({ name: user.display_name }));
      await refresh();
    } catch (cause) {
      if (cause instanceof ApiError && cause.code === 'invalid_request') {
        error = m.users_email_invalid();
      } else {
        failed(cause, m.users_failed());
      }
    }
  }
</script>

<Panel title={m.users_email()}>
  <form onsubmit={save} novalidate>
    <TextField
      label={m.setup_email()}
      bind:value={email}
      {error}
      hint={m.users_email_hint()}
      type="email"
      autocomplete="off"
      spellcheck="false"
    />
    <Button type="submit" disabled={!changed}>{m.users_email_save()}</Button>
  </form>
</Panel>

<style>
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
