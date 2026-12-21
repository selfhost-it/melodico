<script lang="ts">
  import { tick } from 'svelte';
  import { api } from '../api';
  import Button from '../components/Button.svelte';
  import { toast } from '../components/toast.svelte';
  import { m } from '../paraglide/messages';
  import Choice from '../profile/Choice.svelte';
  import Avatar from './Avatar.svelte';
  import DeleteUser from './DeleteUser.svelte';
  import Devices from './Devices.svelte';
  import Email from './Email.svelte';
  import { longDate, qualityLabels, signInLabel, userStatus } from './labels';
  import Libraries from './Libraries.svelte';
  import LinkBox from './LinkBox.svelte';
  import OidcLink from './OidcLink.svelte';
  import Permissions from './Permissions.svelte';
  import {
    patchOf,
    qualities,
    rightsOf,
    sameRights,
    withRole,
    type Quality,
    type Rights
  } from './rights';
  import RolePicker from './RolePicker.svelte';
  import SaveBar from './SaveBar.svelte';
  import { absolute, failed, refresh, type User, type UserList } from './users';

  let {
    user,
    configured,
    counts,
    me,
    ondeleted
  }: {
    user: User;
    configured: boolean;
    counts: UserList['libraries'];
    me: number;
    ondeleted: () => void;
  } = $props();

  const self = $derived(user.id === me);
  const name = $derived(user.display_name);
  const quality = $derived(qualities.map((q) => ({ value: q, label: qualityLabels[q]() })));
  const targets: Partial<Record<keyof Rights, HTMLElement>> = {};
  let resetLink = $state<string>();
  let saving = $state(false);
  let resetting = $state(false);

  // Compare with the values at the first edit. A background refresh must not
  // turn a concurrent change into a field of our PATCH.
  let edit = $state<{ base: Rights; draft: Rights; group: keyof Rights }>();
  const draft = $derived(edit?.draft ?? rightsOf(user));
  function change(group: keyof Rights, next: Rights) {
    const base = edit?.base ?? rightsOf(user);
    edit = sameRights(base, next) ? undefined : { base, draft: next, group };
  }

  async function finishEdit() {
    if (!edit) return;
    const target = targets[edit.group];
    edit = undefined;
    // Wait for the save bar to close and the edited group to lose its inert state.
    await tick();
    target?.focus({ preventScroll: true });
    target?.scrollIntoView({ block: 'nearest' });
  }

  async function save() {
    if (!edit || saving) return;
    saving = true;
    try {
      await api.PATCH('/api/admin/users/{id}', {
        params: { path: { id: user.id } },
        body: patchOf(edit.base, draft)
      });
      toast(m.users_saved({ name }));
      await refresh();
      void finishEdit();
    } catch (error) {
      failed(error, m.users_save_failed({ name }));
    } finally {
      saving = false;
    }
  }

  async function reset() {
    resetting = true;
    try {
      const { data } = await api.POST('/api/admin/users/{id}/password-reset', {
        params: { path: { id: user.id } }
      });
      resetLink = absolute(data!.link);
      toast(m.users_reset_done({ name }));
    } catch (error) {
      failed(error, m.users_failed());
    } finally {
      resetting = false;
    }
  }
</script>

<section class="card" id="user-detail" aria-labelledby="selected-name">
  <header>
    <div class="who">
      <Avatar id={user.id} {name} size={56} />
      <div>
        <h2 id="selected-name">{name}</h2>
        <p>
          @{user.username} · {m.users_since({ date: longDate(user.created_at) })} · {m.plays_count({
            count: user.plays
          })}
        </p>
      </div>
    </div>
    <span class="method" class:linked={configured && user.oidc}>
      {signInLabel(user, configured)}
    </span>
    <div class="actions">
      {#if user.local_password}<Button icon="link" disabled={resetting} onclick={reset}>
          {m.users_reset()}
        </Button>{/if}
      {#if !self}<DeleteUser {user} {ondeleted} />{/if}
    </div>
  </header>
  {#if resetLink}
    {#key resetLink}<LinkBox link={resetLink} label={m.users_reset_link()} />{/key}
  {/if}
  <dl>
    <div>
      <dt>{m.users_email()}</dt>
      <dd>
        {user.email || m.users_no_email()}
        {#if !user.oidc}<Email {user} />{/if}
      </dd>
    </div>
    <div>
      <dt>{m.users_status()}</dt>
      <dd>{userStatus(user)}</dd>
    </div>
    <div>
      <dt>{m.users_shared()}</dt>
      <dd>{user.shared_playlists}</dd>
    </div>
  </dl>
  <OidcLink {user} {configured} {self} />
  <div class="columns">
    <div class="left">
      <section inert={saving} tabindex="-1" aria-label={m.users_role()} bind:this={targets.role}>
        <RolePicker
          value={draft.role}
          locked={self}
          onchange={(role) => change('role', withRole(draft, role))}
        />
      </section>
      <section
        inert={saving}
        tabindex="-1"
        aria-label={m.users_quality()}
        bind:this={targets.max_quality}
      >
        <Choice
          label={m.users_quality()}
          items={quality}
          value={draft.max_quality}
          onchange={(max_quality: Quality) => change('max_quality', { ...draft, max_quality })}
        />
        <p class="hint">{m.users_quality_hint()}</p>
      </section>
      <div inert={saving}>
        <h3 tabindex="-1" bind:this={targets.libraries}>{m.users_libraries()}</h3>
        <Libraries
          value={draft.libraries}
          {counts}
          onchange={(libraries) => change('libraries', { ...draft, libraries })}
        />
      </div>
      <Devices id={user.id} {name} />
    </div>
    <div inert={saving}>
      <h3 tabindex="-1" bind:this={targets.permissions}>{m.users_permissions()}</h3>
      {#if draft.role === 'admin'}<p>{m.users_perm_admin()}</p>{/if}
      <Permissions value={draft} onchange={(next) => change('permissions', next)} />
    </div>
  </div>
  <SaveBar {name} dirty={!!edit} {saving} onsave={save} oncancel={finishEdit} />
</section>

<style>
  .card,
  .left {
    display: flex;
    flex-direction: column;
    gap: 22px;
    min-width: 0;
  }
  .card {
    padding: 22px;
    background: var(--surface-raised);
    border: 1px solid var(--white-07);
    border-radius: var(--radius-panel);
    overflow-wrap: anywhere;
  }
  header,
  .who,
  .actions {
    display: flex;
    align-items: center;
    gap: 14px 20px;
    flex-wrap: wrap;
  }
  .who {
    flex: 1 1 380px;
    gap: 14px;
    flex-wrap: nowrap;
    min-width: 0;
  }
  .actions {
    gap: 10px;
    min-width: 0;
  }
  .actions:empty {
    display: none;
  }
  .actions :global(.btn) {
    min-width: 0;
    max-width: 100%;
    padding-block: 8px;
    white-space: normal;
    overflow-wrap: anywhere;
  }
  h2 {
    margin: 0;
    font: 700 1.5rem/1.1 var(--font-display);
    letter-spacing: var(--tracking-display);
  }
  p {
    margin: 2px 0 0;
    color: var(--text-muted);
    font-size: var(--font-size-md);
  }
  .method {
    background: var(--white-07);
    color: var(--text-3);
    padding: 4px 10px;
    font-size: var(--font-size-sm);
    border-radius: var(--radius-full);
    font-weight: 600;
  }
  .linked {
    color: var(--accent);
    background: color-mix(in srgb, var(--accent) 12%, transparent);
  }
  dl {
    margin: 0;
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(160px, 100%), 1fr));
    gap: 12px 24px;
  }
  dt {
    font-size: var(--font-size-sm);
    color: var(--text-muted);
  }
  dd {
    margin: 4px 0 0;
    font-weight: 600;
  }
  .columns {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(400px, 100%), 1fr));
    gap: 24px 40px;
    align-items: start;
    padding-top: 20px;
    border-top: 1px solid var(--white-07);
  }
  .columns :global(h3),
  .columns :global(.choice .label) {
    margin: 0 0 8px;
    color: var(--text-3);
    font-size: var(--font-size-md);
    font-weight: 600;
  }
  .left :global(.choice) {
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
  }
  .hint {
    margin-top: 10px;
    font-size: var(--font-size-sm);
  }
  @media (max-width: 520px) {
    .card {
      padding: 16px;
    }
    header {
      flex-direction: column;
      align-items: flex-start;
    }
    .who {
      flex: auto;
    }
    .left :global(.options button) {
      padding-inline: 8px;
    }
  }
</style>
