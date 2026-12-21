<script lang="ts">
  import type { Snippet } from 'svelte';
  import Cover from './Cover.svelte';
  import Icon from './Icon.svelte';

  /**
   * The card of an album, artist or playlist in a grid: cover, title link, subtitle and a
   * play button that shows on hover and focus, and always on the item that plays (`current`). The
   * cover opens the same page as the title: a pointer and touch target only, out of the tab order and
   * the accessibility tree, so the keys and screen readers meet one link for the title. `artist`
   * links the artist or renders a snippet for multiple credits at the start of the subtitle.
   * `overlay` adds more on the cover. `tabindex` lets a virtualized grid rove the focus.
   */
  let {
    title,
    subtitle,
    artist,
    href,
    src,
    ratio,
    playLabel,
    onplay,
    playing = false,
    current = false,
    overlay,
    tabindex
  }: {
    title: string;
    subtitle?: string;
    artist?: { name: string; href: string } | Snippet;
    href: string;
    src?: string;
    ratio?: string;
    playLabel?: string;
    onplay?: () => void;
    playing?: boolean;
    current?: boolean;
    overlay?: Snippet;
    tabindex?: number;
  } = $props();
</script>

<article class="card" class:current={current || playing}>
  <div class="art">
    <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- the caller resolves href -->
    <a {href} class="art-link" tabindex="-1" aria-hidden="true">
      <Cover {src} {ratio} seed={title} />
    </a>
    {#if onplay}
      <button type="button" class="play" aria-label={playLabel} onclick={onplay} {tabindex}>
        <Icon name={playing ? 'pause' : 'play'} />
      </button>
    {/if}
    {@render overlay?.()}
  </div>
  <div class="text">
    <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- the caller resolves href -->
    <a {href} class="title" {tabindex}>{title}</a>
    {#if artist}
      <p class="subtitle">
        {#if typeof artist === 'function'}
          {@render artist()}
        {:else}
          <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- the caller resolves href -->
          <a href={artist.href} class="artist" {tabindex}>{artist.name}</a>
        {/if}{subtitle ? ` · ${subtitle}` : ''}
      </p>
    {:else if subtitle}<p class="subtitle">{subtitle}</p>{/if}
  </div>
</article>

<style>
  .card {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
  }

  .art {
    position: relative;
    border-radius: var(--radius-xl);
    overflow: hidden;
  }

  /* A long press opens the menu of the card, not the link preview of iOS. */
  .art-link {
    display: block;
    -webkit-touch-callout: none;
  }

  .art-link > :global(.cover) {
    transition: transform 0.45s var(--ease-out);
  }

  .card:hover .art-link > :global(.cover) {
    transform: scale(1.04);
  }

  .play {
    position: absolute;
    right: 12px;
    bottom: 12px;
    display: grid;
    place-items: center;
    width: 48px;
    height: 48px;
    border: 0;
    border-radius: 50%;
    background: var(--accent);
    color: var(--on-accent);
    box-shadow: var(--shadow-button);
    cursor: pointer;
    opacity: 0;
    transform: translateY(8px) scale(0.9);
    transition:
      opacity 0.2s ease,
      transform var(--duration-medium) var(--ease-out);
  }

  .card:hover .play,
  .card:focus-within .play,
  .current .play {
    opacity: 1;
    transform: none;
  }

  .text {
    min-width: 0;
  }

  .title {
    display: block;
    overflow: hidden;
    font-size: var(--font-size-lg);
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .subtitle {
    margin: 2px 0 0;
    overflow: hidden;
    color: var(--text-muted);
    font-size: var(--font-size-md);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .artist {
    color: inherit;
    text-underline-offset: 3px;
  }

  /* Inside the subtitle, which clips what overflows. */
  .artist:focus-visible {
    outline-offset: -2px;
  }
</style>
