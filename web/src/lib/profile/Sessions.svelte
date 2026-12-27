<script lang="ts">
  import { createQuery } from '@tanstack/svelte-query';
  import { api, ApiError, keys, queryClient } from '../api';
  import Button from '../components/Button.svelte';
  import { focusRow } from '../components/focus';
  import { toast } from '../components/toast.svelte';
  import { formatRelative } from '../i18n/format';
  import { m } from '../paraglide/messages';
  import PageState from '../shell/PageState.svelte';
  import Device from './Device.svelte';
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
  let section = $state<HTMLElement>();

  const places = { home: m.session_home, away: m.session_away };

  function meta(session: (typeof sessions)[number]): string {
    const parts = [
      session.current ? m.session_this() : '',
      session.place ? places[session.place]() : ''
    ];
    return [...parts, session.ip ?? ''].filter(Boolean).join(' · ');
  }

  async function end(id: string, device: string) {
    const row = sessions.filter((session) => !session.current).findIndex((s) => s.id === id);
    try {
      await api.DELETE('/api/me/sessions/{id}', { params: { path: { id } } });
      toast(m.session_revoked({ device }));
    } catch (error) {
      // A 404: the session has ended already, and the refresh drops it; a 403 has its toast already.
      const status = error instanceof ApiError ? error.status : 0;
      if (status !== 404 && status !== 403) toast(m.session_revoke_failed({ device }));
    }
    await queryClient.invalidateQueries({ queryKey: keys.sessions });
    await focusRow(section, row);
  }
</script>

<Section bind:element={section} title={m.sessions_title()}>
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
        <Device icon={session.mobile ? 'phone' : 'desktop'} name={device} meta={meta(session)}>
          <span class="when" class:now={session.current}>
            {session.current
              ? m.session_now()
              : formatRelative(new Date(session.last_seen_at * 1000))}
          </span>
          {#if !session.current}
            <Button
              label={m.session_revoke_named({ device })}
              onclick={() => end(session.id, device)}
            >
              {m.session_revoke()}
            </Button>
          {/if}
        </Device>
      {/each}
    </ul>
  </PageState>
</Section>

<style>
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .when {
    color: var(--text-subtle);
    font-size: var(--font-size-sm);
  }

  .when {
    white-space: nowrap;
    color: var(--text-subtle);
    font-size: var(--font-size-sm);
  }

  .when.now {
    color: var(--accent);
  }
</style>
