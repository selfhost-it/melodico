<script lang="ts">
  import { initials } from '../artists/initials';
  import { m } from '../paraglide/messages';
  import { roleLabels, userStatus } from './labels';
  import { avatarColor, type User } from './users';

  let {
    user,
    self,
    selected,
    onselect
  }: {
    user: User;
    self: boolean;
    selected: boolean;
    onselect: (id: number) => void;
  } = $props();
</script>

<button
  type="button"
  aria-pressed={selected}
  aria-controls="user-detail"
  onclick={() => onselect(user.id)}
>
  <span class="cover" style:--color={avatarColor(user.id)} aria-hidden="true">
    <span class="initial">{initials(user.display_name).slice(0, 1) || '?'}</span>
    {#if user.online}<span class="online">{m.users_online()}</span>{/if}
  </span>
  <span class="caption">
    <span class="name">
      {user.display_name}{#if self}
        <span>{' ' + m.users_you()}</span>{/if}
    </span>
    <span>{roleLabels[user.role]()}</span>
    <span class="state">{userStatus(user)}</span>
  </span>
</button>

<style>
  button {
    display: flex;
    flex-direction: column;
    gap: 10px;
    width: 100%;
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: start;
    cursor: pointer;
  }
  .cover {
    position: relative;
    width: 100%;
    aspect-ratio: 4 / 3;
    border-radius: var(--radius-xl);
    background: radial-gradient(
      130% 120% at 0% 0%,
      var(--color),
      color-mix(in srgb, var(--color) 28%, var(--surface-raised)) 72%
    );
    box-shadow: var(--shadow-card);
    overflow: hidden;
  }
  button[aria-pressed='true'] .cover {
    outline: 2px solid var(--accent);
    outline-offset: 3px;
  }
  button:hover .cover {
    filter: brightness(1.12);
  }
  .initial {
    position: absolute;
    left: 14px;
    bottom: 6px;
    font: 700 4rem/1 var(--font-display);
    letter-spacing: -0.03em;
    color: rgb(11 11 15 / 82%);
  }
  .online {
    position: absolute;
    left: 10px;
    top: 10px;
    display: flex;
    gap: 6px;
    align-items: center;
    height: 22px;
    padding: 0 9px;
    background: rgb(11 11 15 / 72%);
    border-radius: var(--radius-full);
    font-size: var(--font-size-xs);
    font-weight: 700;
  }
  .online::before {
    content: '';
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--success);
  }
  .caption {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding-inline: 2px;
    color: var(--text-muted);
    font-size: var(--font-size-sm);
    overflow-wrap: anywhere;
    max-width: 100%;
    box-sizing: border-box;
  }
  .name {
    color: var(--text-2);
    font-size: var(--font-size-base);
    font-weight: 700;
  }
  button[aria-pressed='true'] .name {
    color: var(--text-strong);
  }
  .state,
  .name span {
    color: var(--text-subtle);
    font-weight: 500;
  }
</style>
