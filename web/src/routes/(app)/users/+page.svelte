<script lang="ts">
  import { resolve } from '$app/paths';
  import { m } from '../../../lib/paraglide/messages';
  import Page from '../../../lib/shell/Page.svelte';
  import PageState from '../../../lib/shell/PageState.svelte';
  import { meQuery } from '../../../lib/shell/session';
  import CreateUser from '../../../lib/users/CreateUser.svelte';
  import Playing from '../../../lib/users/Playing.svelte';
  import UserList from '../../../lib/users/UserList.svelte';
  import UserPanel from '../../../lib/users/UserPanel.svelte';
  import { usersQuery } from '../../../lib/users/users';

  /**
   * The users of the server, for admins: a summary, who is online, the list of
   * users and the card of the one selected.
   */
  const me = meQuery();
  const admin = $derived(me.data?.role === 'admin');
  const list = usersQuery(() => admin);

  /** The id of the user whose card shows: at first, the admin's own. */
  let selected = $state<number>();

  const users = $derived(list.data?.users ?? []);
  const user = $derived(users.find((u) => u.id === (selected ?? me.data?.id)));
  const summary = $derived([
    [m.users_summary_users(), users.length],
    [m.users_summary_online(), users.filter((u) => u.online).length],
    [m.users_summary_admins(), users.filter((u) => u.role === 'admin').length]
  ] as const);
</script>

<nav class="crumbs" aria-label={m.folders_breadcrumb()}>
  <a href={resolve('/(app)/settings/[...section]', { section: '' })}>{m.users_crumb_admin()}</a>
  <span aria-hidden="true">/</span>
  <span aria-current="page">{m.page_users()}</span>
</nav>
<Page title={m.page_users()}>
  {#if me.data && !admin}
    <p class="muted">{m.users_admin_only()}</p>
  {:else}
    <PageState loading={list.isPending} error={list.isError} onretry={() => list.refetch()}>
      {#if list.data && me.data}
        <div class="head">
          <dl>
            {#each summary as [label, count] (label)}
              <div>
                <dt>{label}</dt>
                <dd>{count}</dd>
              </div>
            {/each}
          </dl>
          <CreateUser counts={list.data.libraries} oncreated={(id) => (selected = id)} />
        </div>
        <div class="columns">
          <div class="side">
            <Playing {users} tracks={list.data.playing} />
            <UserList
              {users}
              me={me.data.id}
              selected={user?.id}
              onselect={(id) => (selected = id)}
            />
          </div>
          <div class="detail">
            {#if user}
              {#key user.id}
                <UserPanel
                  {user}
                  counts={list.data.libraries}
                  me={me.data.id}
                  ondeleted={() => (selected = undefined)}
                />
              {/key}
            {/if}
          </div>
        </div>
      {/if}
    </PageState>
  {/if}
</Page>

<style>
  .crumbs {
    display: flex;
    gap: 6px;
    margin-bottom: var(--space-3);
    color: var(--text-subtle);
    font-size: var(--font-size-md);
  }

  .crumbs a {
    color: var(--text-muted);
  }

  .crumbs [aria-current] {
    color: var(--text-2);
  }

  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-4);
    margin-bottom: var(--space-6);
  }

  dl {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-6);
    margin: 0;
  }

  dl div {
    display: flex;
    flex-direction: column-reverse;
  }

  dt {
    color: var(--text-muted);
    font-size: var(--font-size-sm);
  }

  dd {
    margin: 0;
    font-family: var(--font-display);
    font-size: var(--font-size-h2);
    font-weight: 700;
  }

  .columns {
    display: grid;
    grid-template-columns: minmax(18rem, 26rem) minmax(0, 1fr);
    align-items: start;
    gap: var(--space-6);
  }

  @media (max-width: 960px) {
    .columns {
      grid-template-columns: minmax(0, 1fr);
    }
  }

  .side {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  .muted {
    color: var(--text-muted);
  }
</style>
