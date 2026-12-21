<script lang="ts">
  import Cover from '../components/Cover.svelte';
  import Icon from '../components/Icon.svelte';
  import { m } from '../paraglide/messages';
  import RoundPlay from './RoundPlay.svelte';

  let {
    title,
    details,
    label,
    href,
    src,
    color,
    create = false,
    onplay,
    playing = false
  }: {
    title: string;
    details: string;
    label?: string;
    href: string;
    src?: string;
    color?: string | null;
    create?: boolean;
    onplay?: () => void;
    playing?: boolean;
  } = $props();
</script>

<li class:create style:--tint={color}>
  {#if create}
    <div class="plus"><Icon name="plus" size={32} /></div>
  {:else}
    <Cover {src} seed={title} />
  {/if}
  <div class="row">
    <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- the caller resolves href -->
    <a {href}>
      {#if label}<span class="label">{label}</span>{/if}
      <span class="title" {title}>{title}</span>
      <span class="details">{details}</span>
    </a>
    {#if onplay}
      <RoundPlay
        size={48}
        label={playing ? m.action_pause({ title }) : m.action_play({ title })}
        icon={playing ? 'pause' : 'play'}
        onclick={onplay}
      />
    {/if}
  </div>
</li>

<style>
  li {
    box-sizing: border-box;
    position: relative;
    display: flex;
    flex-direction: column;
    padding: 16px;
    gap: 12px;
    border-radius: var(--radius-dialog);
    border: 1px solid var(--white-07);
    background: linear-gradient(
      160deg,
      color-mix(in srgb, var(--tint, var(--surface-raised)) 25%, var(--surface-raised)),
      var(--surface-raised) 60%
    );
    transition:
      border-color 0.2s ease,
      transform 0.2s ease;
  }
  .create {
    border: 1px dashed var(--white-16);
    background: none;
  }
  .plus {
    display: grid;
    place-items: center;
    aspect-ratio: 1;
    background: var(--white-04);
    color: var(--text-3);
  }
  .plus,
  li :global(.cover) {
    border-radius: var(--radius-2xl);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 12px;
    justify-content: space-between;
  }
  a {
    display: flex;
    flex-direction: column;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  a::after {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: var(--radius-dialog);
  }
  a:hover {
    text-decoration: none;
  }
  .label {
    color: var(--text-muted);
    font-size: 0.625rem;
    letter-spacing: 0.12em;
    text-transform: uppercase;
    font-weight: 600;
    margin-bottom: 4px;
  }
  .title {
    font: 700 1.375rem/1.2 var(--font-display);
    letter-spacing: -0.03em;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .details {
    margin-top: 4px;
    font-size: var(--font-size-md);
    color: var(--text-muted);
  }
  li:is(:hover, :focus-within) {
    border-color: var(--white-14);
  }
  @media (prefers-reduced-motion: no-preference) {
    li:is(:hover, :focus-within) {
      transform: translateY(-3px);
    }
  }
</style>
