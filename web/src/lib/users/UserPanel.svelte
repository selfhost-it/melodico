<script lang="ts">
  import { untrack } from 'svelte';
  import { api } from '../api';
  import Button from '../components/Button.svelte';
  import { toast } from '../components/toast.svelte';
  import { m } from '../paraglide/messages';
  import Avatar from './Avatar.svelte';
  import DeleteUser from './DeleteUser.svelte';
  import Devices from './Devices.svelte';
  import Email from './Email.svelte';
  import { longDate, roleLabels } from './labels';
  import Libraries from './Libraries.svelte';
  import LinkBox from './LinkBox.svelte';
  import Panel from './Panel.svelte';
  import Permissions from './Permissions.svelte';
  import { customized, patchOf, rightsOf, sameRights, withRole } from './rights';
  import RolePicker from './RolePicker.svelte';
  import { absolute, failed, refresh, type User, type UserList } from './users';

  /**
   * The card of a user: role, libraries, permissions and quality as a draft that "Salva"
   * sends; the email (without an Authentik link), devices, a link for a new password, and deletion,
   * which act at once.
   */
  let {
    user,
    counts,
    me,
    ondeleted
  }: { user: User; counts: UserList['libraries']; me: number; ondeleted: () => void } = $props();

  const saved = $derived(rightsOf(user));
  let draft = $state(untrack(() => rightsOf(user)));
  const dirty = $derived(!sameRights(saved, draft));
  const self = $derived(user.id === me);
  const name = $derived(user.display_name);
  let resetLink = $state<string>();

  const note = $derived(
    draft.role === 'admin'
      ? m.users_perm_admin()
      : customized(draft)
        ? m.users_perm_custom()
        : m.users_perm_as_role({ role: roleLabels[draft.role]() })
  );

  async function save() {
    try {
      await api.PATCH('/api/admin/users/{id}', {
        params: { path: { id: user.id } },
        body: patchOf(saved, draft)
      });
      toast(m.users_saved({ name }));
      await refresh();
      draft = rightsOf(user);
    } catch (error) {
      failed(error, m.users_save_failed({ name }));
    }
  }

  async function reset() {
    try {
      const { data } = await api.POST('/api/admin/users/{id}/password-reset', {
        params: { path: { id: user.id } }
      });
      resetLink = absolute(data!.link);
      toast(m.users_reset_done({ name }));
    } catch (error) {
      failed(error, m.users_failed());
    }
  }
</script>

<div class="card">
  <header>
    <Avatar id={user.id} {name} size={56} />
    <div class="who">
      <h2>{name}</h2>
      <p>{['@' + user.username, user.email].filter(Boolean).join(' · ')}</p>
      <p>
        {m.users_since({ date: longDate(user.created_at) })} · {m.plays_count({
          count: user.plays
        })}
      </p>
    </div>
    {#if user.local_password}
      <span class="reset"><Button icon="key" onclick={reset}>{m.users_reset()}</Button></span>
    {/if}
  </header>
  {#if resetLink}<LinkBox link={resetLink} label={m.users_reset_link()} />{/if}

  {#if !user.oidc}<Email {user} />{/if}
  <Panel title={m.users_role()}>
    <RolePicker
      value={draft.role}
      locked={self}
      onchange={(role) => (draft = withRole(draft, role))}
    />
  </Panel>
  <Panel title={m.users_libraries()}>
    <Libraries
      value={draft.libraries}
      {counts}
      onchange={(libraries) => (draft = { ...draft, libraries })}
    />
  </Panel>
  <Panel title={m.users_permissions()}>
    {#snippet aside()}<span class="note">{note}</span>{/snippet}
    <Permissions value={draft} onchange={(rights) => (draft = rights)} />
  </Panel>
  <Devices id={user.id} {name} />
  {#if !self}<DeleteUser {user} {ondeleted} />{/if}

  {#if dirty}
    <div class="save" role="region" aria-label={m.users_unsaved({ name })}>
      <span>{m.users_unsaved({ name })}</span>
      <Button variant="ghost" onclick={() => (draft = rightsOf(user))}>{m.users_cancel()}</Button>
      <Button variant="primary" onclick={save}>{m.save()}</Button>
    </div>
  {/if}
</div>

<style>
  .card {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  /* As on the Users page: the new password button at the end of the header, below on a phone. */
  header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-4);
  }

  .who {
    flex: 1 1 14rem;
    min-width: 0;
  }

  /* A long name with no space wraps instead of leaving the page. */
  h2 {
    margin: 0;
    overflow-wrap: anywhere;
    font-size: var(--font-size-h2);
  }

  .who p {
    margin: 2px 0 0;
    color: var(--text-muted);
    font-size: var(--font-size-sm);
  }

  /* The label is long: on a phone it wraps instead of leaving the screen. */
  .reset :global(.btn) {
    padding-block: var(--space-2);
    white-space: normal;
    text-align: start;
  }

  .note {
    color: var(--text-subtle);
    font-size: var(--font-size-sm);
  }

  .save {
    position: sticky;
    bottom: var(--space-4);
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: 12px 12px 12px 18px;
    border: 1px solid var(--white-12);
    border-radius: var(--radius-panel);
    background: var(--surface-menu);
    box-shadow: var(--shadow-menu, 0 12px 32px rgb(0 0 0 / 40%));
  }

  .save span {
    flex: 1;
    font-weight: 600;
  }
</style>
