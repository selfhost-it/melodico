<script lang="ts">
  import { api, ApiError } from '../api';
  import PasswordField from '../auth/PasswordField.svelte';
  import Button from '../components/Button.svelte';
  import Dialog from '../components/Dialog.svelte';
  import TextField from '../components/TextField.svelte';
  import { toast } from '../components/toast.svelte';
  import { m } from '../paraglide/messages';
  import { requirements, type NewAdmin, type Requirement } from '../setup/requirements';
  import Libraries from './Libraries.svelte';
  import Permissions from './Permissions.svelte';
  import { newRights, overridesOf, withRole } from './rights';
  import RolePicker from './RolePicker.svelte';
  import { failed, refresh, type UserList } from './users';

  /**
   * "Crea utente" (in place of the button of the Users page): a username, an optional
   * email, a password twice and the rights; the admin tells the user the password. `oncreated`
   * selects the new user in the list.
   */
  let { counts, oncreated }: { counts: UserList['libraries']; oncreated: (id: number) => void } =
    $props();

  const blank = (): NewAdmin => ({ username: '', email: '', password: '', confirm: '' });

  let open = $state(false);
  let account = $state(blank());
  let rights = $state(newRights());
  let errors = $state<Partial<Record<Requirement, string>>>({});
  let busy = $state(false);
  let form = $state<HTMLFormElement>();

  const messages: Record<Requirement, () => string> = {
    username: m.login_username_missing,
    email: m.users_email_invalid,
    password: m.password_rules,
    match: m.password_mismatch
  };

  // Each opening starts a new user.
  $effect(() => {
    if (!open) return;
    account = blank();
    rights = newRights();
    errors = {};
  });

  /** The field an error of the server is about. */
  function fieldOf(error: unknown): [Requirement, string] | undefined {
    if (!(error instanceof ApiError)) return undefined;
    if (error.code === 'username_taken') return ['username', m.auth_username_taken()];
    if (error.code === 'invalid_username') return ['username', messages.username()];
    if (error.code === 'weak_password') return ['password', messages.password()];
    if (error.code === 'invalid_request') return ['email', messages.email()];
    return undefined;
  }

  async function create(event: SubmitEvent) {
    event.preventDefault();
    const unmet = requirements(account).filter((r) => !r.met);
    errors = Object.fromEntries(unmet.map((r) => [r.key, messages[r.key]()]));
    if (unmet.length > 0) return;
    busy = true;
    const username = account.username.trim();
    try {
      const { data } = await api.POST('/api/admin/users', {
        body: {
          username,
          password: account.password,
          email: account.email.trim() || null,
          role: rights.role,
          overrides: overridesOf(rights),
          libraries: rights.libraries,
          max_quality: rights.max_quality
        }
      });
      open = false;
      toast(m.users_created({ name: username }));
      await refresh();
      oncreated(data!.id);
    } catch (error) {
      const field = fieldOf(error);
      if (field) errors = { [field[0]]: field[1] };
      else failed(error, m.users_failed());
    } finally {
      busy = false;
    }
  }
</script>

<Dialog
  bind:open
  title={m.users_create_title()}
  closeLabel={m.close()}
  initialFocus={() => form?.querySelector('input') ?? undefined}
>
  {#snippet trigger(props)}
    <Button {...props} variant="primary" icon="plus">{m.users_create()}</Button>
  {/snippet}
  <form bind:this={form} onsubmit={create} novalidate>
    <TextField
      label={m.login_username()}
      bind:value={account.username}
      error={errors.username}
      autocomplete="off"
      autocapitalize="none"
      spellcheck="false"
    />
    <TextField
      label={m.setup_email()}
      bind:value={account.email}
      error={errors.email}
      type="email"
      autocomplete="off"
      spellcheck="false"
    />
    <PasswordField
      label={m.login_password()}
      bind:value={account.password}
      error={errors.password}
      autocomplete="new-password"
    />
    <PasswordField
      label={m.setup_password_again()}
      bind:value={account.confirm}
      error={errors.match}
      autocomplete="new-password"
    />
    <p>{m.users_create_note()}</p>
    <RolePicker value={rights.role} onchange={(role) => (rights = withRole(rights, role))} />
    <Libraries
      value={rights.libraries}
      {counts}
      onchange={(libraries) => (rights = { ...rights, libraries })}
    />
    <Permissions value={rights} onchange={(next) => (rights = next)} />
    <div class="actions">
      <Button onclick={() => (open = false)}>{m.users_cancel()}</Button>
      <Button type="submit" variant="primary" disabled={busy}>{m.users_create_submit()}</Button>
    </div>
  </form>
</Dialog>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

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
</style>
