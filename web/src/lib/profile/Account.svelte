<script lang="ts">
  import { untrack } from 'svelte';
  import { api, ApiError, keys, queryClient } from '../api';
  import Button from '../components/Button.svelte';
  import TextField from '../components/TextField.svelte';
  import { toast } from '../components/toast.svelte';
  import { m } from '../paraglide/messages';
  import type { Me } from '../shell/session';
  import Avatar from '../users/Avatar.svelte';
  import { longDate, roleLabels } from '../users/labels';
  import Password from './Password.svelte';
  import Section from './Section.svelte';

  /**
   * The account: the username, the display name and, for a user with a password of melodico, its
   * change. The identity provider manages the name of a user of OIDC.
   */
  let { me }: { me: Me } = $props();

  const access = $derived(
    me.oidc ? (me.local_password ? m.profile_both() : m.profile_authentik()) : m.profile_local()
  );

  let name = $state(untrack(() => me.display_name));
  let nameError = $state<string>();
  let busy = $state(false);

  async function saveName(event: SubmitEvent) {
    event.preventDefault();
    nameError = undefined;
    busy = true;
    try {
      const answer = await api.PUT('/api/me/profile', {
        body: { display_name: name, email: me.email }
      });
      if (answer.data) queryClient.setQueryData(keys.me, answer.data);
      toast(m.profile_saved());
    } catch (error) {
      if (error instanceof ApiError && error.status === 422)
        nameError = m.profile_display_name_invalid();
      // A 403 has its toast already (api/errors.ts).
      else if (!(error instanceof ApiError && error.status === 403)) toast(m.save_failed());
    } finally {
      busy = false;
    }
  }
</script>

<Section
  spacious
  title={m.profile_account()}
  meta={m.profile_since({ role: roleLabels[me.role](), date: longDate(me.created_at) })}
>
  {#snippet avatar()}<Avatar id={me.id} name={me.display_name} size={56} />{/snippet}
  <dl>
    <div>
      <dt>{m.profile_username()}</dt>
      <dd>{me.username}</dd>
    </div>
    <div>
      <dt>{m.users_email()}</dt>
      <dd>{me.email || m.profile_none()}</dd>
    </div>
    <div>
      <dt>{m.profile_access()}</dt>
      <dd>{access}</dd>
    </div>
  </dl>
  <form class="row" onsubmit={saveName}>
    <TextField
      label={m.profile_display_name()}
      bind:value={name}
      required
      maxlength={100}
      autocomplete="name"
      disabled={me.oidc}
      hint={me.oidc ? m.api_forbidden_oidc() : undefined}
      error={nameError}
    />
    {#if !me.oidc}
      <Button type="submit" disabled={busy}>{m.save()}</Button>
    {/if}
  </form>
  {#if me.local_password}
    <Password username={me.username} />
  {:else if me.oidc}
    <p>{m.profile_managed()}</p>
  {/if}
</Section>

<style>
  dl {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(180px, 100%), 1fr));
    gap: var(--space-3) var(--space-6);
    margin: 0;
  }
  dt {
    color: var(--text-muted);
    font-size: var(--font-size-sm);
  }
  dd {
    margin: var(--space-1) 0 0;
    font-weight: 600;
    overflow-wrap: anywhere;
  }
  p {
    margin: 0;
    color: var(--text-muted);
    font-size: var(--font-size-md);
  }
  .row {
    display: flex;
    align-items: flex-start;
    gap: 10px;
  }
  .row > :global(.field) {
    flex: 1;
    min-width: 0;
  }
  .row > :global(.btn) {
    margin-top: 1.75rem;
    min-height: 48px;
  }
</style>
