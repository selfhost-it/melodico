<script lang="ts">
  import type { Snippet } from 'svelte';
  import { tint } from '../components/cover';
  import RoundPlay from './RoundPlay.svelte';

  let {
    label,
    title,
    href,
    details,
    art,
    aside,
    blend,
    playLabel,
    playing,
    onclick
  }: {
    label: string;
    title: string;
    href: string;
    details: string;
    art: Snippet;
    aside: Snippet;
    blend: string;
    playLabel: string;
    playing: boolean;
    onclick: () => void;
  } = $props();
  const id = $props.id();
</script>

<section aria-labelledby={id} style:--row={tint(title)} style:--row-mix={blend}>
  <div class="art" aria-hidden="true">{@render art()}</div>
  <div class="text">
    <div class="head">
      <h2 {id}>{label}</h2>
      {@render aside()}
    </div>
    <h3 {title}>
      <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- the caller resolves href -->
      <a {href} aria-describedby={id + '-detail'}>{title}</a>
    </h3>
    <p id={id + '-detail'}>{details}</p>
  </div>
  <RoundPlay label={playLabel} icon={playing ? 'pause' : 'play'} size={44} {onclick} />
</section>

<style>
  section {
    position: relative;
    display: flex;
    align-items: center;
    padding: 16px;
    gap: 16px;
    border-radius: var(--radius-dialog);
    border: 1px solid var(--white-07);
    background: linear-gradient(
      90deg,
      color-mix(in srgb, var(--row) var(--row-mix), var(--surface-raised)),
      var(--surface-raised) 80%
    );
    transition:
      border-color 0.25s ease,
      transform 0.25s ease;
  }
  section:hover {
    border-color: var(--white-14);
  }
  section:has(a:hover, a:focus-visible) {
    border-color: rgb(255 255 255 / 0.2);
  }
  @media (prefers-reduced-motion: no-preference) {
    section:has(a:hover, a:focus-visible) {
      transform: translateY(-2px);
    }
  }
  .art {
    flex: none;
    width: 72px;
    height: 72px;
    overflow: hidden;
    border-radius: var(--radius-xl);
    box-shadow: 0 12px 24px rgb(0 0 0 / 0.4);
  }
  .text {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
    line-height: 1.12;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: var(--font-size-xs);
    font-weight: 600;
  }
  h2 {
    margin: 0;
    color: var(--text-2);
    font: inherit;
    text-transform: uppercase;
    letter-spacing: 0.14em;
  }
  h3 {
    margin: 4px 0 0;
    font-size: 1.375rem;
    letter-spacing: -0.03em;
    line-height: 1.1;
  }
  a::after {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: var(--radius-dialog);
  }
  p {
    text-wrap: balance;
    margin: 2px 0 0;
    color: var(--text-3);
    font-size: var(--font-size-md);
  }
  @container home (width > 900px) {
    h3 {
      white-space: nowrap;
      overflow: hidden;
      text-overflow: ellipsis;
    }
  }
  @container home (max-width: 360px) {
    section {
      gap: 10px;
    }
    .head {
      flex-wrap: wrap;
      row-gap: 2px;
    }
  }
</style>
