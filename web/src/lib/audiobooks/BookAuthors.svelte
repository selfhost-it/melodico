<script lang="ts">
  import { resolve } from '$app/paths';
  import type { Audiobook } from './types';

  let { book, tabindex }: { book: Audiobook; tabindex?: number } = $props();
</script>

{#each book.authors as name, i (i)}
  {@const id = book.author_ids[i]}
  {#if i},&#32;{/if}
  {#if id}
    <a href={resolve('/(app)/authors/[id]', { id: String(id) })} data-author={id} {tabindex}>
      {name}
    </a>
  {:else}
    {name}
  {/if}
{/each}

<style>
  a {
    color: inherit;
    text-underline-offset: 3px;
  }
  a:hover {
    text-decoration: underline;
  }
  a:focus-visible {
    outline-offset: -2px;
  }
</style>
