<script lang="ts">
  import type { Snippet } from 'svelte';
  import Icon from './Icon.svelte';

  let {
    href,
    name,
    subtitle,
    letter,
    eyebrow,
    tabindex,
    playLabel,
    playing = false,
    onplay,
    picture,
    badge,
    action
  }: {
    href: string;
    name: string;
    subtitle: string;
    letter?: string;
    eyebrow?: string;
    tabindex?: number;
    playLabel: string;
    playing?: boolean;
    onplay: () => void;
    picture: Snippet;
    badge?: Snippet;
    action?: Snippet;
  } = $props();
</script>

<article class="card">
  <div class="art">
    {@render picture()}
    {#if letter}<span class="letter" aria-hidden="true">{letter}</span>{/if}
    {#if badge}<span class="badge">{@render badge()}</span>{/if}
    <button type="button" class="play" aria-label={playLabel} onclick={onplay} {tabindex}>
      <Icon name={playing ? 'pause' : 'play'} />
    </button>
    {@render action?.()}
  </div>
  {#if eyebrow}<p class="eyebrow">{eyebrow}</p>{/if}
  <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- the caller resolves href -->
  <a {href} class="name" {tabindex}>{name}</a>
  <p class="subtitle">{subtitle}</p>
</article>

<style>
  .card {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
  }

  .art {
    position: relative;
    aspect-ratio: 4 / 5;
    border-radius: 18px;
    overflow: hidden;
    background: var(--surface-raised);
    box-shadow: var(--shadow-card);
  }

  .art > :global(.picture) {
    transition: transform 0.4s var(--ease-out);
  }

  .card:hover .art > :global(.picture) {
    transform: scale(1.04);
  }

  .letter {
    position: absolute;
    top: 10px;
    left: 10px;
    display: grid;
    place-items: center;
    min-width: 28px;
    height: 28px;
    padding: 0 8px;
    box-sizing: border-box;
    border-radius: var(--radius-full);
    background: rgba(11, 11, 15, 0.7);
    font-family: var(--font-display);
    font-size: 14px;
    font-weight: 700;
  }

  .badge {
    position: absolute;
    top: 10px;
    right: 10px;
  }

  .play {
    position: absolute;
    z-index: 2;
    right: 10px;
    bottom: 10px;
    display: grid;
    place-items: center;
    width: 46px;
    height: 46px;
    border: 0;
    border-radius: 50%;
    background: var(--accent);
    color: var(--on-accent);
    box-shadow: var(--shadow-button);
    cursor: pointer;
    opacity: 0;
    transform: translateY(6px);
    transition:
      opacity 0.2s ease,
      transform var(--duration-medium) var(--ease-out);
  }

  .card:hover .play,
  .card:focus-within .play {
    opacity: 1;
    transform: none;
  }

  /* On touch there is no hover to show it, and it sits above the link of the card. */
  @media (hover: none) {
    .play {
      opacity: 1;
      transform: none;
    }
  }

  .eyebrow {
    margin: 0 0 -6px;
    color: var(--text-2);
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: var(--tracking-label);
    text-transform: uppercase;
  }

  .name {
    overflow: hidden;
    font-size: var(--font-size-lg);
    font-weight: 600;
    text-overflow: ellipsis;
    text-underline-offset: 3px;
    white-space: nowrap;
    /* A long press opens the context menu, not the link preview of iOS. */
    -webkit-touch-callout: none;
  }

  /* The whole card follows the name link. */
  .name::after {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: 18px;
  }

  .subtitle {
    margin: -6px 0 0;
    overflow: hidden;
    color: var(--text-muted);
    font-size: var(--font-size-md);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
