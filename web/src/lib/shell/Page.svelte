<script lang="ts">
  import type { Snippet } from 'svelte';
  import { m } from '../paraglide/messages';

  /**
   * A page of the app: the title of the document, "<title> – melodico", and its heading. After each
   * navigation the focus goes to the heading (routes/+layout.svelte); `heading` replaces its text.
   */
  let {
    title,
    heading = title,
    children
  }: { title: string; heading?: string; children?: Snippet } = $props();
</script>

<svelte:head><title>{m.page_title({ page: title })}</title></svelte:head>

<h1 class="page-title" tabindex="-1">{heading}</h1>
{@render children?.()}

<style>
  h1 {
    margin: 0 0 var(--space-6);
    font-size: var(--font-size-h1);
    line-height: 1.1;
  }
</style>
