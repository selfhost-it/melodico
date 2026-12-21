<script lang="ts">
  import { m } from '../paraglide/messages';
  import type { User } from './users';

  let { users, linked }: { users: User[]; linked: number } = $props();
  const stats = $derived([
    [m.users_summary_users(), users.length],
    [m.users_summary_admins(), users.filter((u) => u.role === 'admin').length],
    [m.users_summary_online(), users.filter((u) => u.online).length],
    [m.users_summary_linked(), linked]
  ] as const);
</script>

<dl>
  {#each stats as [label, count] (label)}
    <div>
      <dt>{label}</dt>
      <dd>{count}</dd>
    </div>
  {/each}
</dl>

<style>
  dl {
    display: flex;
    flex-wrap: wrap;
    gap: 10px 40px;
    margin: 0;
  }
  div {
    display: flex;
    flex-direction: column-reverse;
    gap: 2px;
  }
  dt {
    color: var(--text-muted);
    font-size: var(--font-size-sm);
  }
  dd {
    margin: 0;
    font: 700 1.75rem/1.4 var(--font-display);
    letter-spacing: var(--tracking-display);
  }
  @media (max-width: 520px) {
    dl {
      display: grid;
      grid-template-columns: repeat(2, 1fr);
      gap: 10px 20px;
      width: 100%;
    }
  }
</style>
