<script lang="ts">
  import type { Snippet } from 'svelte';
  import Icon from '../components/Icon.svelte';
  import { formatNumber } from '../i18n/format';
  import { m } from '../paraglide/messages';
  import { setPageScroller } from '../virtual/scroller';
  import Page from './Page.svelte';
  import { getTopBarHeight } from './topbar';

  /**
   * A page around one long list, as Albums and Artists: from the top bar to the last row everything is in
   * one scroll area, and the title and the `controls` stay below the player. Once the `intro`
   * has scrolled away the bar is compact: the title is small, `facts` sums the intro up in a line, and
   * the active `filter` is a chip that takes the filter away.
   */
  let {
    title,
    facts,
    leadControl,
    filter,
    onclear,
    controls,
    intro,
    children
  }: {
    title: string;
    facts: string;
    leadControl?: Snippet;
    filter?: { label: string; name: string; count: number; clear: string };
    onclear?: () => void;
    controls: Snippet;
    intro: Snippet;
    children: Snippet;
  } = $props();

  let root: HTMLDivElement | undefined = $state();
  let head: HTMLDivElement | undefined = $state();
  let bar = $state(0);
  const topbar = getTopBarHeight();
  const covered = $derived(bar + (topbar?.() ?? 0));
  let compact = $state(false);
  // The content column of the shell scrolls while this page is in it (the styles below).
  const scroller = $derived(root?.closest<HTMLElement>('.content') ?? undefined);

  setPageScroller({
    get el() {
      return scroller;
    },
    get bar() {
      return covered;
    }
  });

  /** A new sort or filter starts below the compact bar, even when its rows are cached. */
  export function showFirst() {
    if (compact && head && scroller) {
      scroller.scrollTop +=
        head.getBoundingClientRect().bottom - scroller.getBoundingClientRect().top - covered;
    }
  }

  // The column outlives the page: the next one starts at its top.
  $effect(() => scroller?.scrollTo(0, 0));

  $effect(() => {
    if (!scroller || !head) return;
    // The bar is as high in both states, so turning compact moves nothing and cannot flicker. Compact
    // too when the list starts right below the bar, hence the 2 px. A busy page gets several crossings
    // in one call: the last one counts.
    const observer = new IntersectionObserver(
      (entries) => (compact = !entries.at(-1)!.isIntersecting),
      { root: scroller, rootMargin: `-${covered + 2}px 0px 0px` }
    );
    observer.observe(head);
    return () => observer.disconnect();
  });
</script>

<div class="list-page" bind:this={root} style:--bar="{covered}px">
  <div class="bar" class:with-control={!!leadControl} class:compact bind:offsetHeight={bar}>
    <div class="lead">
      <Page {title} />
      <p class="facts">{facts}</p>
      {#if leadControl}
        {@render leadControl()}
      {:else if compact && filter}
        <span class="genre">
          <span class="label">{filter.label}</span>
          <span class="name">{filter.name}</span>
          <span class="label">{formatNumber(filter.count)}</span>
          <button
            type="button"
            aria-label={filter.clear}
            title={m.list_filter_clear()}
            onclick={onclear}
          >
            <span class="dot"><Icon name="close" size={14} /></span>
          </button>
        </span>
      {/if}
    </div>
    <div class="controls">{@render controls()}</div>
  </div>
  <div class="intro" bind:this={head}>{@render intro()}</div>
  <div class="list">{@render children()}</div>
</div>

<style>
  /* The window does not scroll, the content column does: one scrollbar, at the edge of the window. */
  :global(.content:has(> main > .list-page)) {
    position: relative;
    height: 100dvh;
    overflow: hidden scroll;
  }

  .bar {
    position: sticky;
    z-index: 20;
    top: var(--topbar-height);
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0 var(--space-4);
    box-sizing: border-box;
    min-height: 72px;
    margin: 0 -40px var(--space-5);
    padding: 0 40px;
    border-bottom: 1px solid transparent;
    background: var(--bg);
    transition:
      background 0.3s ease,
      border-color 0.3s ease,
      box-shadow 0.3s ease;
  }

  .bar.with-control {
    column-gap: 10px;
  }
  .with-control .lead {
    flex-basis: 256px;
    /* Reserve the same space in both header states. Even with the sidebar
       open, the genre must have room for a short name and a four-digit count. */
    min-width: min(100%, 316px);
  }
  @media (min-width: 1101px) and (max-width: 1160px) {
    .with-control .lead {
      min-width: 290px;
      gap: 4px;
    }
    .with-control .controls {
      gap: 6px;
    }
    .with-control :global(.album-sort),
    .with-control :global(.genre-choice) {
      padding-inline: 8px;
      gap: 5px;
    }
  }
  @media (max-width: 1100px) {
    .with-control .facts {
      display: none;
    }
  }
  @media (max-width: 800px) {
    .with-control .lead {
      flex-basis: 100%;
    }
    .with-control .controls {
      width: 100%;
      flex-wrap: nowrap;
      justify-content: flex-end;
    }
  }

  .bar.compact {
    border-bottom-color: var(--white-12);
    background: rgba(11, 11, 15, 0.86);
    box-shadow: var(--shadow-cover);
    backdrop-filter: blur(16px) saturate(140%);
  }

  /* The width asked for does not follow the content: the bar wraps alike in both states. */
  .lead {
    display: flex;
    flex: 1 1 200px;
    align-items: center;
    gap: var(--space-4);
    min-width: 0;
    height: 52px;
  }

  .lead :global(h1) {
    flex: none;
    margin: 0;
    line-height: 1;
    transition: font-size 0.32s var(--ease-out);
  }

  .compact .lead :global(h1) {
    font-size: 1.375rem;
  }

  .facts {
    flex: 0 999 auto;
    min-width: 0;
    margin: 0;
    overflow: hidden;
    color: var(--text-muted);
    font-size: var(--font-size-md);
    font-variant-numeric: tabular-nums;
    text-overflow: ellipsis;
    white-space: nowrap;
    opacity: 0;
    visibility: hidden;
    transform: translateY(8px);
    transition:
      opacity 0.22s ease,
      transform 0.32s var(--ease-out),
      visibility 0.22s;
  }

  .compact .facts {
    opacity: 1;
    visibility: visible;
    transform: none;
  }

  .genre {
    display: flex;
    flex: 0 1 auto;
    align-items: center;
    gap: 6px;
    min-width: 0;
    height: 36px;
    padding-left: 14px;
    border-radius: var(--radius-full);
    background: var(--text);
    color: var(--bg);
    font-size: var(--font-size-md);
    font-weight: 600;
    white-space: nowrap;
    animation: pop 0.3s var(--ease-out);
  }

  .label {
    flex: none;
    color: var(--surface-track);
    font-weight: 500;
  }

  .name {
    flex: 0 1 auto;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .genre button {
    display: grid;
    flex: none;
    place-items: center;
    width: 44px;
    height: 44px;
    margin: -4px -2px -4px -8px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: none;
    color: inherit;
    cursor: pointer;
  }

  .dot {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border-radius: 50%;
    background: rgba(11, 11, 15, 0.08);
  }

  .genre button:hover .dot {
    background: rgba(11, 11, 15, 0.18);
  }

  .genre button:focus-visible {
    outline: none;
  }

  .genre button:focus-visible .dot {
    outline: 2px solid var(--bg);
  }

  @keyframes pop {
    from {
      opacity: 0;
      transform: scale(0.8);
    }
  }

  .controls {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
  }

  /* With the bottom padding of main, as high as the window below the bar: a list that loads or gets short
     starts right below the bar, and leaves it as it is. */
  .list {
    min-height: calc(100dvh - var(--bar) - 56px);
    margin-top: var(--space-5);
  }

  /* What takes the focus scrolls into view below the bar. Not as a scroll padding of the column: a control
     of the bar would then count as out of view, and its focus would scroll the page. */
  .intro :global(button),
  .list :global(:is(a, button)) {
    scroll-margin-top: calc(var(--bar) + 20px);
  }

  /* Little room beside the controls: it goes to the filter name. */
  @media (max-width: 1100px) {
    .facts:has(+ .genre),
    .genre > .label:first-child,
    .controls :global(.select-label) {
      display: none;
    }
  }

  @media (max-width: 800px) {
    .bar {
      margin-inline: -16px;
      padding: 0 16px 8px;
    }

    .list {
      min-height: calc(100dvh - var(--bar) - 48px);
    }

    /* One row for the controls of a phone: the sort gives way. */
    .controls {
      gap: 8px;
      max-width: 100%;
    }

    .controls :global(.select) {
      flex: 1 1 140px;
      min-width: 0;
      max-width: max-content;
    }

    .controls :global(.select > span) {
      overflow: hidden;
      text-overflow: ellipsis;
    }
  }
</style>
