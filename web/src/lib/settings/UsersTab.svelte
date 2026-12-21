<script lang="ts">
  import PageState from '../shell/PageState.svelte';
  import { meQuery, serverQuery } from '../shell/session';
  import OidcCard from '../users/OidcCard.svelte';
  import UserCards from '../users/UserCards.svelte';
  import UserDetail from '../users/UserDetail.svelte';
  import type { usersQuery } from '../users/users';
  import type { connectionsQuery } from './settings';

  let {
    list,
    connections
  }: {
    list: ReturnType<typeof usersQuery>;
    connections: ReturnType<typeof connectionsQuery>;
  } = $props();

  const me = meQuery();
  const server = serverQuery();
  let selected = $state<number>();
  const users = $derived(list.data?.users ?? []);
  const user = $derived(
    users.find((u) => u.id === selected) ?? users.find((u) => u.id === me.data?.id)
  );
  const configured = $derived(!!server.data?.admin?.oidc);
  const linked = $derived(configured ? users.filter((u) => u.oidc).length : 0);
</script>

<PageState loading={list.isPending} error={list.isError} onretry={() => list.refetch()}>
  {#if list.data && me.data}
    <div class="users">
      <UserCards
        {users}
        {linked}
        me={me.data.id}
        selected={user?.id}
        onselect={(id) => (selected = id)}
      />
      {#if user}
        {#key user.id}
          <UserDetail
            {user}
            {configured}
            counts={list.data.libraries}
            me={me.data.id}
            ondeleted={() => (selected = undefined)}
          />
        {/key}
      {/if}
      <OidcCard
        {connections}
        {linked}
        oidc={server.data?.admin?.oidc}
        publicUrl={server.data?.public_url}
      />
    </div>
  {/if}
</PageState>

<style>
  .users {
    display: flex;
    flex-direction: column;
    gap: 28px;
    max-width: 1180px;
  }
</style>
