<script lang="ts">
  import type { Snippet } from 'svelte';
  let { large, children }: { large: boolean; children: Snippet } = $props();
</script>

<ul class:large>{@render children()}</ul>

<style>
  ul {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    grid-auto-rows: 126px;
    gap: 16px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .large {
    grid-template-columns: 380px repeat(2, minmax(0, 1fr));
    grid-template-rows: repeat(3, minmax(0, 1fr));
  }
  .large > :global(li:first-child) {
    grid-row: span 3;
  }
  @container home (max-width:900px) {
    ul,
    .large {
      grid-template-columns: minmax(0, 1fr);
    }
    .large {
      grid-template-rows: auto;
    }
    .large > :global(li:first-child) {
      grid-row: auto;
    }
  }
</style>
