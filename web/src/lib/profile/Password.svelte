<script lang="ts">
  import { api, ApiError, keys, queryClient } from '../api';
  import PasswordField from '../auth/PasswordField.svelte';
  import Button from '../components/Button.svelte';
  import TextField from '../components/TextField.svelte';
  import { toast } from '../components/toast.svelte';
  import { m } from '../paraglide/messages';

  /**
   * The change of a password of melodico: the current one, the new one (the rules of docs/auth.md), which
   * can show since there is no second field, and whether the other devices sign out.
   */
  let { username }: { username: string } = $props();

  let current = $state('');
  let next = $state('');
  let shown = $state(false);
  let revokeOthers = $state(true);
  const rules = $props.id();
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
      shown = false;
      toast(revokeOthers ? m.password_changed_revoked() : m.password_changed());
      if (revokeOthers) void queryClient.invalidateQueries({ queryKey: keys.sessions });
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
  <div class="fields">
    <TextField
      label={m.password_current()}
      type="password"
      bind:value={current}
      required
      autocomplete="current-password"
    />
    <PasswordField
      label={m.password_new()}
      bind:value={next}
      bind:shown
      required
      minlength={10}
      maxlength={128}
      autocomplete="new-password"
      invalid={weak}
      aria-describedby={rules}
    />
  </div>
  <p id={rules} class:weak>{m.password_rules()}</p>
  <div class="actions">
    <label>
      <input
        type="checkbox"
        bind:checked={revokeOthers}
        disabled={busy}
      />{m.password_revoke_others()}
    </label>
    <Button type="submit" disabled={busy}>{m.password_change()}</Button>
  </div>
</form>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    padding-top: 18px;
    border-top: 1px solid var(--white-06);
  }

  h3 {
    margin: 0;
    font: inherit;
    font-weight: 600;
  }
  .fields {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(200px, 100%), 1fr));
    gap: var(--space-3);
  }
  p {
    margin: 0;
    color: var(--text-subtle);
    font-size: var(--font-size-sm);
  }
  .weak {
    color: var(--danger);
  }
  .actions {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 12px;
  }
  label {
    display: flex;
    align-items: center;
    gap: 10px;
    cursor: pointer;
  }
  input {
    width: 18px;
    height: 18px;
    accent-color: var(--accent);
  }
</style>
