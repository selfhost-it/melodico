<script lang="ts">
  import { resolve } from '$app/paths';
  import { api, keys, queryClient } from '../api';
  import Button from '../components/Button.svelte';
  import Icon from '../components/Icon.svelte';
  import { toast } from '../components/toast.svelte';
  import { m } from '../paraglide/messages';
  import { longDate, oidcState } from './labels';
  import { failed, refresh, type User } from './users';

  let { user, configured, self }: { user: User; configured: boolean; self: boolean } = $props();
  const status = $derived(oidcState(user, configured));
  let busy = $state(false);

  async function unlink() {
    busy = true;
    try {
      await api.DELETE('/api/admin/users/{id}/oidc', { params: { path: { id: user.id } } });
      toast(m.users_unlinked({ name: user.display_name }));
      if (self) await queryClient.invalidateQueries({ queryKey: keys.me });
    } catch (error) {
      failed(error, m.users_failed());
    } finally {
      await refresh();
      busy = false;
    }
  }
</script>

<div class="link" class:linked={status === 'linked'}>
  <Icon name="key" size={18} />
  <div>
    {#if status === 'off'}
      <strong>{m.users_oidc_off()}</strong>
      <p>
        <a href={resolve('/(app)/settings/[...section]', { section: 'services' })}>
          {m.users_oidc_setup()}
        </a>
      </p>
    {:else if status === 'linked'}
      <strong>{m.users_oidc_linked()}</strong>
      <p>
        {#if user.email}
          {user.oidc_linked_at == null
            ? m.users_verified({ email: user.email })
            : m.users_verified_since({ email: user.email, date: longDate(user.oidc_linked_at) })}
        {/if}
        {user.local_password ? m.users_password_too() : m.users_only()}
      </p>
    {:else if status === 'missing'}
      <strong>{m.users_not_linkable()}</strong>
      <p>{m.users_need_email()}</p>
    {:else}
      <strong>{m.users_pending()}</strong>
      <p>{m.users_first_login({ email: user.email! })}</p>
    {/if}
  </div>
  {#if status === 'linked' && user.local_password}
    <Button onclick={unlink} disabled={busy}>{m.users_unlink()}</Button>
  {/if}
</div>

<style>
  .link {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    padding: 14px 16px;
    border-radius: var(--radius-2xl);
    background: var(--white-04);
    border: 1px solid var(--white-07);
    color: var(--text-subtle);
  }
  .link > div {
    flex: 1;
    min-width: 0;
  }
  .linked {
    color: var(--accent);
    background: color-mix(in srgb, var(--accent) 7%, var(--surface-raised));
    border-color: color-mix(in srgb, var(--accent) 28%, transparent);
  }
  strong {
    color: var(--text);
    font-weight: 600;
  }
  p {
    margin: 4px 0 0;
    font-size: var(--font-size-md);
    color: var(--text-muted);
  }
  a {
    color: inherit;
    text-decoration: underline;
  }
  @media (max-width: 520px) {
    .link {
      flex-wrap: wrap;
    }
    .link > div {
      flex-basis: calc(100% - 32px);
    }
  }
</style>
