<script lang="ts">
  import { api, ApiError } from '../api';
  import Button from '../components/Button.svelte';
  import Switch from '../components/Switch.svelte';
  import TextField from '../components/TextField.svelte';
  import { toast } from '../components/toast.svelte';
  import { m } from '../paraglide/messages';

  /**
   * The change of a password of melodico: the current one, the new one (the rules of docs/auth.md) and
   * whether the other devices sign out.
   */
  let { username }: { username: string } = $props();

  let current = $state('');
  let next = $state('');
  let revokeOthers = $state(false);
  let weak = $state(false);
  let busy = $state(false);

  async function change(event: SubmitEvent) {
    event.preventDefault();
    weak = false;
    busy = true;
    try {
      await api.PUT('/api/me/password', {
        body: { current, new: next, revoke_others: revokeOthers }
      });
      current = next = '';
      toast(m.password_changed());
    } catch (error) {
      const status = error instanceof ApiError ? error.status : 0;
      if (status === 422) weak = true;
      else if (status === 429) toast(m.password_too_many());
      // A 403, such as a wrong current password, has its toast already (api/errors.ts).
      else if (status !== 403) toast(m.save_failed());
    } finally {
      busy = false;
    }
  }
</script>

<form onsubmit={change}>
  <h3>{m.password_title()}</h3>
  <!-- For the password managers: the account whose password changes. -->
  <input type="text" name="username" value={username} autocomplete="username" hidden />
  <TextField
    label={m.password_current()}
    type="password"
    bind:value={current}
    required
    autocomplete="current-password"
  />
  <TextField
    label={m.password_new()}
    type="password"
    bind:value={next}
    required
    minlength={10}
    maxlength={128}
    autocomplete="new-password"
    hint={weak ? undefined : m.password_rules()}
    error={weak ? m.password_rules() : undefined}
  />
  <Switch label={m.password_revoke_others()} bind:checked={revokeOthers} />
  <div><Button type="submit" disabled={busy}>{m.password_change()}</Button></div>
</form>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    max-width: 32rem;
    padding-top: var(--space-4);
    border-top: 1px solid var(--white-06);
  }

  h3 {
    margin: 0;
    font-size: var(--font-size-xl);
  }
</style>
