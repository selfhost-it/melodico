<script lang="ts">
  import type { Snippet } from 'svelte';

  let {
    title,
    avatar,
    meta,
    spacious = false,
    element = $bindable(),
    children
  }: {
    title: string;
    avatar?: Snippet;
    meta?: string;
    spacious?: boolean;
    element?: HTMLElement;
    children: Snippet;
  } = $props();

  const id = $props.id();
</script>

<section bind:this={element} aria-labelledby={id} class:spacious>
  <div class="heading">
    {@render avatar?.()}
    <div>
      <h2 {id}>{title}</h2>
      {#if meta}<p>{meta}</p>{/if}
    </div>
  </div>
  {@render children()}
</section>

<style>
  section {
    display: flex;
    flex-direction: column;
    min-width: 0;
    gap: var(--space-4);
    padding: var(--space-5);
    border: 1px solid var(--white-07);
    border-radius: var(--radius-panel);
    background: var(--surface-raised);
  }

  .spacious {
    gap: var(--space-5);
  }
  .heading {
    display: flex;
    gap: 14px;
    align-items: center;
  }
  p {
    margin: 2px 0 0;
    color: var(--text-muted);
    font-size: var(--font-size-md);
  }

  h2 {
    font-family: var(--font-display);
    letter-spacing: var(--tracking-display);
    margin: 0;
    font-size: var(--font-size-h4);
    line-height: 1.1;
  }
</style>
