<script lang="ts">
  import Cover from '../components/Cover.svelte';
  import Icon from '../components/Icon.svelte';
  import type { IconName } from '../components/icons';
  import { m } from '../paraglide/messages';
  import type { Mix } from './home';
  import Mosaic from './Mosaic.svelte';
  import RoundPlay from './RoundPlay.svelte';

  let {
    title,
    kind,
    details,
    when,
    href,
    src,
    color,
    icon,
    mix,
    onclick,
    onplay,
    playing = false
  }: {
    title: string;
    kind: string;
    details: string;
    when?: string;
    href?: string;
    src?: string;
    color?: string | null;
    icon?: IconName;
    mix?: Mix;
    onclick?: () => void;
    onplay?: () => void;
    playing?: boolean;
  } = $props();
</script>

{#snippet text()}
  <span class="kind">{kind}</span>
  <span class="title" {title}>{title}</span>
  <span class="details">
    {#if when}<span class="artist">{details}</span>{details ? ' · ' : ''}{when}{:else}{details}{/if}
  </span>
{/snippet}

<li>
  <div class="card" class:action={icon} class:playable={onplay} style:--tint={color}>
    <div class="art" aria-hidden="true">
      {#if icon}<Icon name={icon} size={22} />
      {:else if mix}<Mosaic {mix} />
      {:else}<Cover {src} seed={title} />{/if}
    </div>
    {#if href}
      <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- the caller resolves href -->
      <a class="text" {href}>{@render text()}</a>
    {:else if onclick}
      <button class="text" type="button" {onclick}>{@render text()}</button>
    {:else}
      <div class="text">{@render text()}</div>
    {/if}
    {#if onplay}
      <div class="control">
        <RoundPlay
          size={44}
          label={playing ? m.action_pause({ title }) : m.action_play({ title })}
          icon={playing ? 'pause' : 'play'}
          onclick={onplay}
        />
      </div>
    {/if}
  </div>
</li>

<style>
  li {
    container: card / inline-size;
    min-height: 0;
  }
  .card {
    position: relative;
    display: flex;
    align-items: center;
    gap: 16px;
    height: 100%;
    box-sizing: border-box;
    overflow: hidden;
    border-radius: var(--radius-dialog);
    border: 1px solid var(--white-07);
    background: linear-gradient(
      90deg,
      color-mix(in srgb, var(--tint, var(--surface-raised)) 30%, var(--surface-raised)),
      var(--surface-raised) 70%
    );
    transition:
      transform 0.35s cubic-bezier(0.4, 0, 0.2, 1),
      border-color 0.35s ease;
  }
  .art {
    display: grid;
    place-items: center;
    flex: none;
    height: 100%;
    aspect-ratio: 1;
    overflow: hidden;
    contain: size;
  }
  .art :global(.cover) {
    border-radius: 0;
    box-shadow: none;
  }
  .art :global(.mosaic) {
    width: 100%;
  }
  .action {
    border: 1px dashed var(--white-16);
    background: none;
    color: var(--text-3);
  }
  .action .art {
    background: var(--white-04);
  }
  .text {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
    padding: 16px 16px 16px 0;
    font: inherit;
    text-align: left;
    color: var(--text-muted);
    text-decoration: none;
    overflow-wrap: anywhere;
  }
  button.text {
    border: 0;
    background: none;
    cursor: pointer;
  }
  a::after,
  button.text::after {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: var(--radius-dialog);
  }
  .kind {
    font-size: 0.625rem;
    letter-spacing: 0.12em;
    text-transform: uppercase;
    font-weight: 600;
  }
  .title {
    color: var(--text);
    font-size: var(--font-size-lg);
    font-weight: 600;
  }
  .title,
  .details {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    overflow: hidden;
    -webkit-line-clamp: 2;
    line-clamp: 2;
  }
  .details {
    font-size: var(--font-size-md);
    -webkit-line-clamp: 3;
    line-clamp: 3;
  }
  .artist {
    display: inline-block;
    max-width: 100%;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    vertical-align: bottom;
  }
  .action .details {
    color: var(--text-3);
  }
  .control {
    position: absolute;
    right: 16px;
    opacity: 0;

    transition:
      opacity 0.3s ease,
      transform 0.35s cubic-bezier(0.4, 0, 0.2, 1);
  }
  .control :global(button) {
    border: 2px solid transparent;
    background-clip: padding-box;
  }
  .card:is(:hover, :focus-within) {
    border-color: var(--white-16);
  }
  @media (prefers-reduced-motion: no-preference) {
    .control {
      transform: scale(0.9);
    }
    .card:is(:hover, :focus-within) {
      transform: translateY(-3px);
    }
  }
  .card:is(:hover, :focus-within) .control {
    opacity: 1;
    transform: none;
  }
  .playable:is(:hover, :focus-within) .text {
    padding-right: 66px;
  }
  @media (hover: none) {
    .control {
      opacity: 1;
      transform: none;
    }
    .playable .text {
      padding-right: 66px;
    }
  }
  @container card (max-width:350px) {
    .card {
      gap: 10px;
    }
    .control {
      right: auto;
      left: 12px;
    }
    .playable .text,
    .playable:is(:hover, :focus-within) .text {
      padding-right: 8px;
    }
    .text {
      line-height: 1.2;
    }
  }
</style>
