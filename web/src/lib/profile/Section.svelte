<script lang="ts">
  import type { Snippet } from 'svelte';

  /** A panel of the profile page, in the style of the panels of the Users page. */
  let { title, children }: { title: string; children: Snippet } = $props();

  const id = $props.id();
</script>

<section aria-labelledby={id}>
  <h2 {id}>{title}</h2>
  {@render children()}
</section>

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    padding: var(--space-5);
    border: 1px solid var(--white-07);
    border-radius: var(--radius-panel);
    background: var(--surface-raised);
  }

  h2 {
    margin: 0;
    font-size: var(--font-size-h4);
    line-height: 1.1;
  }
</style>
