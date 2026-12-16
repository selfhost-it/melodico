<script lang="ts">
  import { onMount, type Snippet } from 'svelte';
  import { cubicIn } from 'svelte/easing';
  import { prefersReducedMotion } from 'svelte/motion';
  import type { TransitionConfig } from 'svelte/transition';
  import Icon from '../../components/Icon.svelte';
  import { m } from '../../paraglide/messages';

  /**
   * The frame of the full players, of the music and of the radio: it opens over the island, with the
   * art, the status, the title and "Riduci il player" at the top; `details` goes below the title and
   * `children` below the head.
   */
  let {
    label,
    title,
    ambient,
    art,
    status,
    details,
    children,
    onclose
  }: {
    label: string;
    title: string;
    /** The color of the background at the top. */
    ambient?: string | null;
    art: Snippet;
    status: Snippet;
    details: Snippet;
    children: Snippet;
    onclose: () => void;
  } = $props();

  let reduce: HTMLButtonElement | undefined = $state();
  onMount(() => reduce?.focus());

  /**
   * Closing ("Riduci il player", Escape, a click outside), the full player shrinks back up into the
   * island, the opening ("drop" below) the other way round; with reduced motion it only fades out.
   */
  const shrink: (node: Element) => TransitionConfig = () =>
    prefersReducedMotion.current
      ? { duration: 120, css: (t) => `opacity: ${t}` }
      : {
          duration: 300,
          easing: cubicIn,
          css: (t) => `opacity: ${t}; transform: scaleY(${0.15 + 0.85 * t})`
        };
</script>

<!-- Escape anywhere in the full player closes it, as in a popover. -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<section
  id="player-panel"
  class="panel"
  class:ambient
  style:--ambient={ambient}
  aria-label={label}
  out:shrink
  onkeydown={(event) => {
    if (event.key === 'Escape') onclose();
  }}
>
  <div class="head">
    {@render art()}
    <div class="meta">
      <p class="status">{@render status()}</p>
      <p class="title" {title}>{title}</p>
      {@render details()}
    </div>
    <button
      bind:this={reduce}
      type="button"
      class="btn btn-icon reduce"
      aria-label={m.player_close()}
      aria-expanded="true"
      aria-controls="player-panel"
      onclick={onclose}
    >
      <Icon name="chevron-up" size={18} />
    </button>
  </div>

  {@render children()}
</section>

<style>
  /* Fixed where the island sits at the top of the page (TopBar.svelte): the page scrolls under it. */
  .panel {
    position: fixed;
    z-index: 30;
    top: 20px;
    /* Beside the scrollbar of the page (shell/ListPage.svelte), as the island. */
    right: calc(40px + var(--scrollbar, 0px));
    display: flex;
    flex-direction: column;
    gap: 14px;
    box-sizing: border-box;
    width: min(440px, calc(100vw - 32px));
    max-height: calc(100dvh - 40px);
    overflow-y: auto;
    padding: 18px;
    border: 1.5px solid var(--accent);
    border-radius: var(--radius-island);
    background: var(--surface-island);
    box-shadow: var(--shadow-island);
    /* It grows downwards out of the island, as wide as it: no horizontal stretch. */
    transform-origin: top right;
    animation: drop 0.45s cubic-bezier(0.2, 0.8, 0.2, 1) both;
  }

  /* Half the ambient color: the muted text keeps its WCAG AA contrast on it. */
  .ambient {
    background: linear-gradient(
      180deg,
      color-mix(in srgb, var(--ambient) 50%, #000) 0%,
      var(--surface-island) 75%
    );
  }

  .head {
    display: flex;
    align-items: flex-start;
    gap: 16px;
  }

  .meta {
    flex: 1;
    min-width: 0;
    padding-top: 2px;
  }

  .status,
  .title {
    margin: 0;
  }

  .status {
    color: var(--text-3);
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: 0.14em;
    text-transform: uppercase;
  }

  /* Two lines at most, then an ellipsis: a long title keeps the waveform and the controls in place.
     The whole title is in its tooltip and, for a screen reader, in the text. */
  .title {
    display: -webkit-box;
    margin-top: 6px;
    overflow: hidden;
    font-family: var(--font-display);
    font-size: 22px;
    font-weight: 700;
    line-height: 1.05;
    letter-spacing: -0.02em;
    overflow-wrap: anywhere;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
  }

  .reduce {
    flex: none;
    margin: -8px -8px 0 0;
  }

  /* The padding of the top bar on a narrow screen. */
  @media (max-width: 800px) {
    .panel {
      right: calc(16px + var(--scrollbar, 0px));
    }
  }

  @keyframes drop {
    from {
      border-radius: 40px;
      opacity: 0.4;
      transform: scaleY(0.15);
    }

    to {
      opacity: 1;
      transform: none;
    }
  }
</style>
