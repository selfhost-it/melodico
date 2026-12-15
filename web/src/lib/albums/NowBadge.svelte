<script lang="ts">
  import { m } from '../paraglide/messages';

  /** "In ascolto" on the album that plays, "In pausa" once paused. */
  let { playing }: { playing: boolean } = $props();
</script>

<span class="now" class:paused={!playing}>
  <span class="eq" aria-hidden="true"><span></span><span></span><span></span></span>
  {playing ? m.albums_now_playing() : m.albums_now_paused()}
</span>

<style>
  .now {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 4px 9px;
    border-radius: var(--radius-full);
    background: rgba(11, 11, 15, 0.8);
    color: var(--text);
    font-size: var(--font-size-xs);
    font-weight: 600;
    white-space: nowrap;
  }

  .eq {
    display: flex;
    align-items: flex-end;
    gap: 2px;
    height: 10px;
  }

  .eq span {
    width: 2px;
    height: 10px;
    background: var(--accent);
    transform-origin: bottom;
    animation: eq 0.9s ease-in-out infinite;
  }

  .eq span:nth-child(2) {
    animation-delay: -0.3s;
  }

  .eq span:nth-child(3) {
    animation-delay: -0.6s;
  }

  .paused .eq span {
    animation-play-state: paused;
  }

  @keyframes eq {
    0%,
    100% {
      transform: scaleY(0.3);
    }

    50% {
      transform: scaleY(1);
    }
  }
</style>
