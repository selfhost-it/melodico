<script lang="ts">
  import type { Snippet } from 'svelte';

  /**
   * A panel of the page Users: a heading, an optional note or action, the content. The
   * panels of the card of a user are `h3` below its name; a panel of the page itself is `level` 2.
   */
  let {
    title,
    level = 3,
    aside,
    children
  }: { title: string; level?: 2 | 3; aside?: Snippet; children: Snippet } = $props();

  const id = $props.id();
</script>

<section class="panel" aria-labelledby={id}>
  <div class="head">
    <svelte:element this={`h${level}`} {id} class="title">{title}</svelte:element>
    {@render aside?.()}
  </div>
  {@render children()}
</section>

<style>
  .panel {
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: var(--space-5);
    border: 1px solid var(--white-07);
    border-radius: var(--radius-panel);
    background: var(--surface-raised);
  }

  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--space-3);
  }

  .title {
    /* A long name without spaces wraps instead of widening the panel. */
    min-width: 0;
    overflow-wrap: anywhere;
    margin: 0;
    font-family: var(--font-display);
    font-size: var(--font-size-h4);
    line-height: 1.1;
    letter-spacing: var(--tracking-display);
  }
</style>
