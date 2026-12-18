<script lang="ts">
  import type { Snippet } from 'svelte';

  /**
   * A row of cards under the tiles of the Home: its title, a link to the whole list
   * and up to five cards, as list items, in a grid of five columns (two under 900 px).
   */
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
  <ul>{@render children()}</ul>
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

  ul {
    display: grid;
    grid-template-columns: repeat(5, minmax(0, 1fr));
    gap: 24px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  @media (max-width: 900px) {
    ul {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
</style>
