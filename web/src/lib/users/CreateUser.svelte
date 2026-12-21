<script lang="ts">
  import { api, ApiError } from '../api';
  import PasswordField from '../auth/PasswordField.svelte';
  import Button from '../components/Button.svelte';
  import Dialog from '../components/Dialog.svelte';
  import TextField from '../components/TextField.svelte';
  import { toast } from '../components/toast.svelte';
  import { m } from '../paraglide/messages';
  import Icon from '../components/Icon.svelte';
  import { accountRequirements } from '../setup/requirements';
  import { failed, refresh } from './users';

  let { oncreated }: { oncreated: (id: number) => void } = $props();

  const blank = () => ({ username: '', email: '', password: '' });
  type Requirement = keyof ReturnType<typeof blank>;

  let open = $state(false);
  let account = $state(blank());
  let errors = $state<Partial<Record<Requirement, string>>>({});
  let busy = $state(false);
  let form = $state<HTMLFormElement>();

  const messages: Record<Requirement, () => string> = {
    username: m.login_username_missing,
    email: m.users_email_invalid,
    password: m.password_rules
  };

  // Clear the password when the dialog closes.
  $effect(() => {
    if (open) return;
    account = blank();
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
    if (busy) return;
    const unmet = accountRequirements(account).filter((r) => !r.met);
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
          role: 'user'
        }
      });
      open = false;
      toast(m.users_created());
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
    <button type="button" class="tile" {...props}>
      <span class="plus"><Icon name="plus" size={18} /></span>
      <span>{m.users_create()}<small>{m.users_credentials()}</small></span>
    </button>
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
      hint={m.users_create_email()}
      error={errors.email}
      type="email"
      autocomplete="off"
      spellcheck="false"
    />
    <PasswordField
      label={m.login_password()}
      bind:value={account.password}
      hint={m.users_create_note()}
      error={errors.password}
      autocomplete="new-password"
    />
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

  :global(.dialog):has(form) {
    width: min(520px, calc(100% - 32px));
  }
  .tile {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    width: 100%;
    aspect-ratio: 4/3;
    gap: 10px;
    padding: 14px;
    border: 1px dashed var(--white-18);
    border-radius: var(--radius-xl);
    background: rgb(255 255 255 / 2%);
    color: var(--text-2);
    font: inherit;
    font-weight: 600;
    cursor: pointer;
  }
  .tile:hover {
    background: var(--white-06);
  }
  .plus {
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    border-radius: 50%;
    color: var(--text-3);
    background: var(--white-08);
  }
  small {
    display: block;
    margin-top: 2px;
    color: var(--text-subtle);
    font-weight: 400;
    font-size: var(--font-size-sm);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--space-2);
  }
</style>
