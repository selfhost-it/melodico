<script lang="ts">
  import { createQuery } from '@tanstack/svelte-query';
  import { api, ApiError, keys, queryClient } from '../api';
  import Button from '../components/Button.svelte';
  import Icon from '../components/Icon.svelte';
  import { toast } from '../components/toast.svelte';
  import { formatRelative } from '../i18n/format';
  import { m } from '../paraglide/messages';
  import PageState from '../shell/PageState.svelte';
  import { signOut } from '../shell/session';
  import Section from './Section.svelte';

  /**
   * The signed-in browsers of the user, as "Dispositivi connessi" of the Users page: device, network
   * and address, last activity, and a button that ends the session. The keys of the apps have their
   * own panel (AppKeys).
   */
  const devices = createQuery(() => ({
    queryKey: keys.sessions,
    queryFn: async () => (await api.GET('/api/me/sessions')).data ?? []
  }));
  const sessions = $derived((devices.data ?? []).filter((d) => d.kind === 'session'));

  const places = { home: m.session_home, away: m.session_away };

  function meta(session: (typeof sessions)[number]): string {
    const parts = [
      session.current ? m.session_this() : '',
      session.place ? places[session.place]() : ''
    ];
    return [...parts, session.ip ?? ''].filter(Boolean).join(' · ');
  }

  async function end(id: string, device: string) {
    try {
      await api.DELETE('/api/me/sessions/{id}', { params: { path: { id } } });
      toast(m.session_revoked({ device }));
    } catch (error) {
      // A 404: the session has ended already, and the refresh drops it; a 403 has its toast already.
      const status = error instanceof ApiError ? error.status : 0;
      if (status !== 404 && status !== 403) toast(m.session_revoke_failed({ device }));
    }
    await queryClient.invalidateQueries({ queryKey: keys.sessions });
  }
</script>

<Section title={m.sessions_title()}>
  <PageState
    loading={devices.isPending}
    error={devices.isError}
    onretry={() => devices.refetch()}
    empty={sessions.length === 0}
    emptyIcon="desktop"
    emptyTitle={m.sessions_empty()}
  >
    <ul>
      {#each sessions as session (session.id)}
        {@const device = session.device ?? m.session_unknown()}
        <li>
          <span class="icon"><Icon name={session.mobile ? 'phone' : 'desktop'} size={18} /></span>
          <span class="text">
            <span class="name">{device}</span>
            <span class="meta">{meta(session)}</span>
          </span>
          <span class="when" class:now={session.current}>
            {session.current
              ? m.session_now()
              : formatRelative(new Date(session.last_seen_at * 1000))}
          </span>
          {#if session.current}
            <Button onclick={signOut}>{m.session_sign_out()}</Button>
          {:else}
            <Button
              label={m.session_revoke_named({ device })}
              onclick={() => end(session.id, device)}
            >
              {m.session_revoke()}
            </Button>
          {/if}
        </li>
      {/each}
    </ul>
  </PageState>
</Section>

<style>
  ul {
    display: flex;
    flex-direction: column;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 14px;
    min-height: 60px;
    padding: var(--space-2) 0;
    border-top: 1px solid var(--white-06);
  }

  .icon {
    display: grid;
    flex: none;
    place-items: center;
    width: 40px;
    height: 40px;
    border-radius: var(--radius-xl);
    background: var(--white-06);
    color: var(--text-3);
  }

  .text {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 10rem;
  }

  .name {
    font-weight: 600;
  }

  .meta,
  .when {
    color: var(--text-subtle);
    font-size: var(--font-size-sm);
  }

  .when {
    white-space: nowrap;
  }

  .when.now {
    color: var(--accent);
  }
</style>
