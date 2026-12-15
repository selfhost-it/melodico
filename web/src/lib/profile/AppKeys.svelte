<script lang="ts">
  import { createQuery } from '@tanstack/svelte-query';
  import { api, ApiError, keys, queryClient } from '../api';
  import type { components } from '../api/schema';
  import Badge from '../components/Badge.svelte';
  import Button from '../components/Button.svelte';
  import TextField from '../components/TextField.svelte';
  import { toast } from '../components/toast.svelte';
  import { formatRelative } from '../i18n/format';
  import { m } from '../paraglide/messages';
  import PageState from '../shell/PageState.svelte';
  import Connect from './Connect.svelte';
  import NewKeyDialog from './NewKeyDialog.svelte';
  import Section from './Section.svelte';

  /**
   * The keys of the Subsonic apps (docs/auth.md, "Keys for the apps"): one per device, created with
   * its name, shown once, listed with its last use and client, revoked here.
   */
  let { username, address }: { username: string; address: string } = $props();

  const list = createQuery(() => ({
    queryKey: keys.appKeys,
    queryFn: async () => (await api.GET('/api/me/app-keys')).data ?? []
  }));

  let name = $state('');
  let nameError = $state<string>();
  let busy = $state(false);
  let created = $state<components['schemas']['NewAppKey']>();

  // A key joins the devices too (GET /api/me/sessions).
  const refresh = () =>
    Promise.all(
      [keys.appKeys, keys.sessions].map((queryKey) => queryClient.invalidateQueries({ queryKey }))
    );

  async function create(event: SubmitEvent) {
    event.preventDefault();
    nameError = undefined;
    busy = true;
    try {
      created = (await api.POST('/api/me/app-keys', { body: { name } })).data;
      name = '';
      await refresh();
    } catch (error) {
      if (error instanceof ApiError && error.status === 422) nameError = m.key_name_invalid();
      else if (!(error instanceof ApiError && error.status === 403)) toast(m.save_failed());
    } finally {
      busy = false;
    }
  }

  async function revoke(id: number, keyName: string) {
    try {
      await api.DELETE('/api/me/app-keys/{id}', { params: { path: { id } } });
      toast(m.key_revoked({ name: keyName }));
    } catch (error) {
      // A 404: the key is revoked already, and the refresh drops it; a 403 has its toast already.
      const status = error instanceof ApiError ? error.status : 0;
      if (status !== 404 && status !== 403) toast(m.key_revoke_failed({ name: keyName }));
    }
    await refresh();
  }

  const lastUse = (at: number | null | undefined) =>
    at ? m.key_last_used({ when: formatRelative(new Date(at * 1000)) }) : m.key_never_used();
</script>

<Section title={m.keys_title()}>
  <p class="intro">{m.keys_intro()}</p>
  <form class="create" onsubmit={create}>
    <TextField
      label={m.key_name()}
      placeholder={m.key_name_placeholder()}
      bind:value={name}
      required
      maxlength={100}
      autocomplete="off"
      error={nameError}
    />
    <Button type="submit" variant="primary" icon="plus" disabled={busy}>{m.key_create()}</Button>
  </form>
  <PageState
    loading={list.isPending}
    error={list.isError}
    onretry={() => list.refetch()}
    empty={list.data?.length === 0}
    emptyIcon="phone"
    emptyTitle={m.keys_empty()}
  >
    <ul>
      {#each list.data ?? [] as key (key.id)}
        <li>
          <span class="text">
            <span class="name">
              {key.name}
              {#if key.reenter}<Badge>{m.key_reenter()}</Badge>{/if}
            </span>
            <span class="meta">
              {[key.hint ? `••••${key.hint}` : '', key.client ?? '', lastUse(key.last_used_at)]
                .filter(Boolean)
                .join(' · ')}
            </span>
            {#if key.reenter}<span class="meta">{m.key_reenter_hint()}</span>{/if}
          </span>
          <Button
            label={m.key_revoke_named({ name: key.name })}
            onclick={() => revoke(key.id, key.name)}
          >
            {m.key_revoke()}
          </Button>
        </li>
      {/each}
    </ul>
  </PageState>
  <Connect {address} {username} />
</Section>
{#if created}
  <NewKeyDialog
    name={created.name}
    secret={created.key}
    {address}
    {username}
    onclose={() => (created = undefined)}
  />
{/if}

<style>
  .intro {
    margin: 0;
    color: var(--text-muted);
  }

  .create {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    gap: var(--space-3);
  }

  .create > :global(.field) {
    flex: 1;
    min-width: 16rem;
  }

  .create > :global(.btn) {
    margin-top: 1.75rem;
  }

  ul {
    display: flex;
    flex-direction: column;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    gap: 14px;
    min-height: 60px;
    padding: var(--space-2) 0;
    border-top: 1px solid var(--white-06);
  }

  .text {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .name {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    font-weight: 600;
  }

  .meta {
    color: var(--text-subtle);
    font-size: var(--font-size-sm);
  }
</style>
