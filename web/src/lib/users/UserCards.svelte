<script lang="ts">
  import SearchField from '../components/SearchField.svelte';
  import { m } from '../paraglide/messages';
  import CreateUser from './CreateUser.svelte';
  import { matchesUser } from './labels';
  import UserCard from './UserCard.svelte';
  import UserStats from './UserStats.svelte';
  import type { User } from './users';

  let {
    users,
    linked,
    me,
    selected,
    onselect
  }: {
    users: User[];
    linked: number;
    me: number;
    selected?: number;
    onselect: (id: number) => void;
  } = $props();

  let search = $state('');
  const shown = $derived(users.filter((user) => matchesUser(user, search)));
</script>

<div class="head">
  <UserStats {users} {linked} />
  <SearchField label={m.users_search()} placeholder={m.users_search()} bind:value={search} />
</div>
<ul aria-label={m.users_list()}>
  {#each shown as user (user.id)}
    <li><UserCard {user} self={me === user.id} selected={selected === user.id} {onselect} /></li>
  {/each}
  <li>
    <CreateUser
      oncreated={(id) => {
        search = '';
        onselect(id);
      }}
    />
  </li>
</ul>
{#if shown.length === 0}<p>{m.users_none()}</p>{/if}

<style>
  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    justify-content: space-between;
    gap: 16px 32px;
  }
  .head :global(.search) {
    width: min(300px, 100%);
    height: 48px;
    border-radius: var(--radius-xl);
    background: var(--surface-field);
    border-color: var(--white-18);
    font-size: var(--font-size-lg);
  }
  ul {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: 20px;
    list-style: none;
    margin: 0;
    padding: 0;
  }
  li {
    min-width: 0;
  }
  p {
    color: var(--text-muted);
    margin: 0;
  }
</style>
