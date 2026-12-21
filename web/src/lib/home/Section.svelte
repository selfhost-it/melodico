<script lang="ts">
  import type { Snippet } from 'svelte';

  let {
    title,
    href,
    more,
    children
  }: { title: string; href: string; more: string; children: Snippet } = $props();
  const id = $props.id();
</script>

<section aria-labelledby={id}>
  <div class="head">
    <h2 {id}>{title}</h2>
    <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- the caller resolves href -->
    <a {href}>{more}</a>
  </div>
  {@render children()}
</section>

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: 18px;
  }

  .head {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    column-gap: 12px;
  }

  h2 {
    margin: 0;
    font-size: 1.5rem;
    letter-spacing: -0.03em;
  }

  a {
    display: flex;
    align-items: center;
    min-height: 44px;
    white-space: nowrap;
    color: var(--text-3);
    font-size: var(--font-size-md);
    font-weight: 600;
  }

  a:hover {
    color: var(--text);
    text-decoration: underline;
  }
</style>
