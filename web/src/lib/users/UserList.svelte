<script lang="ts">
  import SearchField from '../components/SearchField.svelte';
  import { m } from '../paraglide/messages';
  import Avatar from './Avatar.svelte';
  import { longDate, roleLabels, userStatus } from './labels';
  import type { User } from './users';

  /**
   * The users: colored initials, name, email, state, the day
   * they joined and their plays. A search narrows the list by name, username or email.
   */
  let {
    users,
    me,
    selected,
    onselect
  }: {
    users: User[];
    me: number;
    /** The id of the user whose card the page shows. */
    selected: number | undefined;
    onselect: (id: number) => void;
  } = $props();

  let search = $state('');
  const needle = $derived(search.trim().toLocaleLowerCase());
  const shown = $derived(
    users.filter((user) =>
      [user.display_name, user.username, user.email ?? ''].some((text) =>
        text.toLocaleLowerCase().includes(needle)
      )
    )
  );
</script>

<div class="list">
  <SearchField
    label={m.users_search()}
    placeholder={m.users_search_placeholder()}
    bind:value={search}
  />
  <ul aria-label={m.users_list()}>
    {#each shown as user (user.id)}
      <li>
        <button
          type="button"
          aria-current={selected === user.id ? 'true' : undefined}
          onclick={() => onselect(user.id)}
        >
          <Avatar id={user.id} name={user.display_name} />
          <span class="text">
            <span class="name">
              {user.display_name}
              {#if user.id === me}<span class="muted">{m.users_you()}</span>{/if}
            </span>
            <span class="meta">{user.email ?? m.users_no_email()}</span>
            <span class="meta" class:online={user.online && !user.disabled}>
              {userStatus(user)}
            </span>
          </span>
          <span class="side">
            <span class={['role', user.role]}>{roleLabels[user.role]()}</span>
            <span>{m.users_since({ date: longDate(user.created_at) })}</span>
            <span>{m.plays_count({ count: user.plays })}</span>
          </span>
        </button>
      </li>
    {/each}
  </ul>
  {#if shown.length === 0}
    <p class="muted">{m.users_none()}</p>
  {/if}
</div>

<style>
  .list {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    container-type: inline-size;
  }

  ul {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  button {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    align-items: center;
    gap: var(--space-3);
    width: 100%;
    padding: 10px 12px;
    border: 1px solid transparent;
    border-radius: var(--radius-2xl);
    background: none;
    color: inherit;
    font: inherit;
    text-align: start;
    cursor: pointer;
  }

  button:hover {
    background: var(--white-05);
  }

  button[aria-current] {
    border-color: var(--white-12);
    background: var(--surface-raised);
  }

  .text,
  .side {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .text {
    flex: 1;
  }

  .side {
    gap: 2px;
    align-items: flex-end;
    color: var(--text-subtle);
    font-size: var(--font-size-sm);
  }

  /* The role as a pill, as on the Users page: the accent for an admin. */
  .role {
    padding: 3px 10px;
    border-radius: var(--radius-full);
    background: var(--white-05);
    color: var(--text-muted);
    font-size: var(--font-size-xs);
    font-weight: 700;
  }

  .role.user {
    background: var(--white-12);
    color: var(--text-2);
  }

  .role.admin {
    background: var(--accent);
    color: var(--on-accent);
  }

  .name {
    overflow-wrap: anywhere;
    font-weight: 600;
  }

  /* An email has no space: it breaks anywhere rather than be cut. */
  .meta {
    overflow-wrap: anywhere;
    color: var(--text-muted);
    font-size: var(--font-size-sm);
  }

  .meta.online {
    color: var(--accent);
  }

  .muted {
    margin: 0;
    color: var(--text-muted);
    font-weight: 400;
  }

  /* A narrow list, as on a phone: role, date and plays go on one line under the name. */
  @container (max-width: 24rem) {
    .side {
      grid-column: 2;
      flex-flow: row wrap;
      align-items: center;
      gap: 2px var(--space-2);
    }
  }
</style>
