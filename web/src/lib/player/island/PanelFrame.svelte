<script lang="ts">
  import { onMount, type Snippet } from 'svelte';
  import { prefsQuery } from '../../shell/session';
  import { imageTint, panelTint } from './tint';
  import Icon from '../../components/Icon.svelte';
  import { m } from '../../paraglide/messages';

  let {
    phase,
    showLyrics = false,
    label,
    title,
    ambient,
    image,
    art,
    status,
    details,
    children,
    onclose
  }: {
    showLyrics?: boolean;
    phase: 'in' | 'out';
    label: string;
    title: string;
    /** The color of the background at the top. */
    ambient?: string | null;
    image?: string;
    art: Snippet;
    status: Snippet;
    details: Snippet;
    children: Snippet;
    onclose: () => void;
  } = $props();

  // Radio and books have no album color. Discard a late decode if the source changed.
  const prefs = prefsQuery();
  let sampled = $state<string | null>(null);
  $effect(() => {
    sampled = null;
    if (!image || !prefs.data?.ambient) return;
    let active = true;
    void imageTint(image).then((color) => {
      if (active) sampled = panelTint(color);
    });
    return () => {
      active = false;
    };
  });
  const tint = $derived(ambient ?? sampled);

  let reduce: HTMLButtonElement | undefined = $state();
  onMount(() => reduce?.focus({ preventScroll: true }));
</script>

<!-- Escape anywhere in the full player closes it, as in a popover. -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<section
  id="player-panel"
  class="panel {phase}"
  class:showLyrics
  class:ambient={!!tint}
  style:--tint={tint}
  aria-label={label}
  onkeydown={(event) => {
    // The speed menu keeps focus on its trigger while its options live in a portal.
    if (event.key === 'Escape' && !event.defaultPrevented && !document.querySelector('.menu'))
      onclose();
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
  .panel {
    position: absolute;
    z-index: 30;
    top: calc(100% + 8px);
    right: 0;
    display: flex;
    flex-direction: column;
    gap: 14px;
    box-sizing: border-box;
    width: min(440px, calc(100vw - 32px));
    max-height: calc(100dvh - var(--topbar-height, 72px) - 16px);
    overflow-y: auto;
    overscroll-behavior: contain;
    padding: 18px;
    border-radius: var(--radius-island);
    background: var(--surface-island);
    box-shadow: var(--island-edge), var(--shadow-island);
    transform-origin: top right;
  }

  .showLyrics {
    height: 860px;
  }

  @media (max-width: 600px), (max-height: 760px) {
    .showLyrics .status,
    .showLyrics :global(.details),
    .showLyrics :global(.record),
    .showLyrics :global(.volume) {
      display: none;
    }
    .showLyrics :global(.art),
    .showLyrics :global(.cover) {
      width: 48px;
      height: 48px;
    }
    .showLyrics .title {
      margin-top: 0;
      font-size: 17px;
      line-height: 1.2;
      -webkit-line-clamp: 1;
      line-clamp: 1;
    }
  }

  .in {
    animation: panel-in 0.2s cubic-bezier(0.2, 0.8, 0.2, 1) both;
  }

  .out {
    animation: panel-out 0.16s cubic-bezier(0.4, 0, 1, 1) both;
    pointer-events: none;
  }

  .ambient {
    background: linear-gradient(
      180deg,
      color-mix(in srgb, var(--tint) 55%, var(--surface-island)) 0%,
      var(--surface-island) 70%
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

  @keyframes panel-in {
    from {
      opacity: 0;
      transform: translateY(-8px) scale(0.98);
    }
    to {
      opacity: 1;
      transform: none;
    }
  }

  @keyframes panel-out {
    from {
      opacity: 1;
      transform: none;
    }
    to {
      opacity: 0;
      transform: translateY(-8px) scale(0.98);
    }
  }
</style>
