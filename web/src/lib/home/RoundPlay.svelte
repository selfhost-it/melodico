<script lang="ts">
  import Icon from '../components/Icon.svelte';
  import type { IconName } from '../components/icons';

  /** The round play button of the tiles of the Home, in the accent. */
  let {
    label,
    onclick,
    icon = 'play',
    size = 52
  }: { label: string; onclick: () => void; icon?: IconName; size?: number } = $props();
</script>

<button type="button" class="play" aria-label={label} {onclick} style:--size="{size}px">
  <Icon name={icon} size={Math.round(size * 0.42)} />
</button>

<style>
  .play {
    position: relative;
    z-index: 2;
    display: grid;
    flex: none;
    place-items: center;
    width: var(--size);
    height: var(--size);
    border: 0;
    border-radius: 50%;
    background: var(--accent);
    color: var(--on-accent);
    box-shadow: var(--shadow-button);
    cursor: pointer;
    transition: transform 0.15s ease;
  }

  @media (prefers-reduced-motion: no-preference) {
    .play:hover {
      transform: scale(1.08);
    }
  }
</style>
