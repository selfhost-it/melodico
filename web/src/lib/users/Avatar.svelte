<script lang="ts">
  import { initials } from '../artists/initials';
  import { avatarColor } from './users';

  /**
   * The colored initials of a user. Only decoration: the name is written next to it.
   */
  let { id, name, size = 40 }: { id: number; name: string; size?: number } = $props();
</script>

<span class="avatar" style:--size="{size}px" style:background={avatarColor(id)} aria-hidden="true">
  {initials(name).slice(0, 1) || '?'}
</span>

<style>
  .avatar {
    display: grid;
    flex: none;
    place-items: center;
    box-sizing: border-box;
    width: var(--size);
    height: var(--size);
    border-radius: 50%;
    color: var(--on-accent);
    font-size: calc(var(--size) * 0.38);
    font-weight: 700;
  }
</style>
