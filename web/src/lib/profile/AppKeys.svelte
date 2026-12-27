<script lang="ts">
  import { createQuery } from '@tanstack/svelte-query';
  import { api, ApiError, keys, queryClient } from '../api';
  import type { components } from '../api/schema';
  import Device from './Device.svelte';
  import Button from '../components/Button.svelte';
  import { focusRow } from '../components/focus';
  import TextField from '../components/TextField.svelte';
  import { toast } from '../components/toast.svelte';
  import { formatRelative } from '../i18n/format';
  import { m } from '../paraglide/messages';
  import PageState from '../shell/PageState.svelte';
  import Connect from './Connect.svelte';
  import NewKeyDialog from './NewKeyDialog.svelte';
  import RevokeKey from './RevokeKey.svelte';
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
  let section = $state<HTMLElement>();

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

  async function revoke(id: number, keyName: string, row: number) {
    try {
      await api.DELETE('/api/me/app-keys/{id}', { params: { path: { id } } });
      toast(m.key_revoked({ name: keyName }));
    } catch (error) {
      // A 404: the key is revoked already, and the refresh drops it; a 403 has its toast already.
      const status = error instanceof ApiError ? error.status : 0;
      if (status !== 404 && status !== 403) toast(m.key_revoke_failed({ name: keyName }));
    }
    await refresh();
    await focusRow(section, row);
  }

  const lastUse = (at: number | null | undefined) =>
    at ? m.key_last_used({ when: formatRelative(new Date(at * 1000)) }) : m.key_never_used();
</script>

<Section bind:element={section} title={m.keys_title()}>
  <p class="intro">{m.keys_intro()}</p>
  <PageState loading={list.isPending} error={list.isError} onretry={() => list.refetch()}>
    {#if list.data?.length}
      <ul>
        {#each list.data as key, row (key.id)}
          <Device
            icon="key"
            name={key.name}
            badge={key.reenter ? m.key_reenter() : undefined}
            meta={[key.hint ? `••••${key.hint}` : '', key.client, lastUse(key.last_used_at)]
              .filter(Boolean)
              .join(' · ')}
          >
            <RevokeKey
              name={key.name}
              label={m.key_revoke_named({ name: key.name })}
              onrevoke={() => revoke(key.id, key.name, row)}
            >
              {m.key_revoke()}
            </RevokeKey>
          </Device>
        {/each}
      </ul>
    {:else}
      <p class="intro">{m.keys_empty()}</p>
    {/if}
  </PageState>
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
  {#if list.data?.length === 0}<Connect {address} {username} />{/if}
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
    font-size: var(--font-size-md);
  }

  .create {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    gap: var(--space-3);
  }

  .create > :global(.field) {
    flex: 1 1 180px;
    min-width: 0;
  }

  .create > :global(.btn) {
    min-height: 48px;
    margin-top: 1.75rem;
  }

  @media (max-width: 540px) {
    .create > :global(.btn) {
      margin-top: 0;
    }
    .create > :global(.field) {
      flex-basis: 100%;
    }
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
</style>
