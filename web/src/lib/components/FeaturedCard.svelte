<script lang="ts">
  import type { Snippet } from 'svelte';
  import Icon from './Icon.svelte';

  let {
    href,
    name,
    eyebrow,
    subtitle,
    playLabel,
    playing,
    onplay,
    picture
  }: {
    href: string;
    name: string;
    eyebrow: string;
    subtitle: string;
    playLabel: string;
    playing: boolean;
    onplay: () => void;
    picture: Snippet;
  } = $props();
</script>

<article>
  {@render picture()}
  <span class="eyebrow">{eyebrow}</span>
  <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- the caller resolves href -->
  <a {href}>{name}</a>
  <span class="subtitle">{subtitle}</span>
  <button type="button" aria-label={playLabel} onclick={onplay}>
    <Icon name={playing ? 'pause' : 'play'} size={18} />
  </button>
</article>

<style>
  article {
    position: relative;
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    gap: 4px;
    box-sizing: border-box;
    aspect-ratio: 16 / 11;
    padding: 0 80px 20px 22px;
    overflow: hidden;
    border-radius: 22px;
    background: var(--surface-raised);
    box-shadow: 0 18px 44px rgba(0, 0, 0, 0.45);
    container-type: inline-size;
    isolation: isolate;
  }

  article > :global(.picture) {
    z-index: -2;
    transition: transform 0.4s var(--ease-out);
  }

  article:hover > :global(.picture) {
    transform: scale(1.04);
  }

  article::before {
    content: '';
    position: absolute;
    z-index: -1;
    inset: 0;
    background: linear-gradient(180deg, rgba(11, 11, 15, 0) 40%, rgba(11, 11, 15, 0.85));
  }

  .eyebrow,
  a,
  .subtitle {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .eyebrow {
    color: var(--text-2);
    font-size: var(--font-size-sm);
    font-weight: 600;
    letter-spacing: 0.14em;
    text-transform: uppercase;
  }

  a {
    color: white;
    font: 700 clamp(20px, 13cqw, 32px)/1 var(--font-display);
    letter-spacing: var(--tracking-display);
  }

  a::after {
    content: '';
    position: absolute;
    inset: 0;
  }

  .subtitle {
    font-size: var(--font-size-md);
    color: var(--text-3);
  }

  button {
    position: absolute;
    bottom: 18px;
    right: 18px;
    display: grid;
    place-items: center;
    width: 52px;
    height: 52px;
    border: 0;
    border-radius: 50%;
    background: var(--accent);
    color: var(--on-accent);
    box-shadow: 0 8px 20px rgba(0, 0, 0, 0.45);
    cursor: pointer;
    opacity: 0;
    transform: translateY(8px) scale(0.9);
    transition:
      opacity 0.2s ease,
      transform 0.25s var(--ease-out);
  }

  article:hover button,
  article:focus-within button {
    opacity: 1;
    transform: none;
  }

  @media (hover: none) {
    button {
      opacity: 1;
      transform: none;
    }
  }
</style>
