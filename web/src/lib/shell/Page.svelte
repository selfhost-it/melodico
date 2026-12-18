<script lang="ts">
  import type { Snippet } from 'svelte';
  import { m } from '../paraglide/messages';
  import { getTopBarHeight } from './topbar';

  /**
   * A page of the app: the title of the document, "<title> – melodico", and its heading. After each
   * navigation the focus goes to the heading (routes/+layout.svelte); `heading` replaces its text.
   */
  let {
    title,
    heading = title,
    children
  }: { title: string; heading?: string; children?: Snippet } = $props();

  // In the signed-in shell only. ListPage supplies its own sticky heading and controls.
  const topbar = getTopBarHeight();
  const pinned = $derived(!!topbar && !!children);
  let edge = $state<HTMLDivElement>();
  let compact = $state(false);
  $effect(() => {
    if (!edge || !topbar) return;
    const observer = new IntersectionObserver(
      (entries) => (compact = !entries.at(-1)!.isIntersecting),
      { rootMargin: `-${topbar()}px 0px 0px` }
    );
    observer.observe(edge);
    return () => observer.disconnect();
  });
</script>

<svelte:head><title>{m.page_title({ page: title })}</title></svelte:head>

{#if pinned}<div bind:this={edge}></div>{/if}
<h1 class="page-title" class:pinned class:compact tabindex="-1">{heading}</h1>
{@render children?.()}

<style>
  h1 {
    margin: 0 0 var(--space-6);
    font-size: var(--font-size-h1);
    line-height: 1.1;
  }

  .pinned {
    position: sticky;
    top: var(--topbar-height);
    z-index: 20;
    display: flex;
    align-items: center;
    min-height: var(--title-height);
    background: var(--bg);
    transition: font-size 0.32s var(--ease-out);
  }

  .compact {
    font-size: 1.375rem;
    box-shadow: 0 1px var(--white-12);
  }
</style>
