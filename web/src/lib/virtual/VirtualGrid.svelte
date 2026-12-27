<script lang="ts" generics="T">
  import { createVirtualizer } from '@tanstack/svelte-virtual';
  import { onDestroy, tick, untrack, type Snippet } from 'svelte';
  import { columnsFor } from './grid';
  import { focusedIndex, nextIndex, tabStop } from './keys';
  import { followList, getPageScroller } from './scroller';

  /**
   * A responsive grid of square covers with captions that renders only the rows on screen. It scrolls
   * with the page in a ListPage, else in its own scroll container: give it a height. Arrows, Page
   * Up/Down, Home and End move the focus (roving tabindex): the item snippet puts `tabindex` on its
   * controls.
   */
  let {
    items,
    label,
    item,
    minWidth = 188,
    columns,
    gap = 24,
    rowGap = 32,
    captionHeight = 56,
    aspect = 1,
    active = $bindable(0)
  }: {
    items: readonly T[];
    /** The accessible name of the list. */
    label: string;
    item: Snippet<[item: T, tabindex: number]>;
    /** The smallest width of a cover: the columns follow the cover size. */
    minWidth?: number;
    /** The columns for a width and the gap, in place of those of `minWidth`. */
    columns?: (width: number, gap: number) => number;
    gap?: number;
    rowGap?: number;
    /** The height under the cover: title and subtitle. */
    captionHeight?: number;
    /** The height of a cover over its width: 1.25 for the 4:5 pictures of the artists. */
    aspect?: number;
    /** The item that holds the tab stop. */
    active?: number;
  } = $props();

  const page = getPageScroller();
  let box = $state<HTMLDivElement>();
  const scroller = $derived(page ? page.el : box);
  // Where the list starts in the scroll area, and how much of its top the bar of the page covers.
  let offset = $state(0);
  const covered = $derived(page?.bar ?? 0);
  $effect(() => {
    if (page?.el && box) return followList(page.el, box, (px) => (offset = px));
  });
  let width = $state(0);
  // Watch a block with no rows in it. Neither a change in the column count nor
  // a new page of items can change its height during observer delivery.
  let initial = true;
  let frame = 0;
  function resize(next: number) {
    // The binding reads once at mount, before paint and outside observer delivery.
    // The first rows and the scroll range need the real column count immediately.
    if (initial) {
      initial = false;
      width = next;
      return;
    }
    cancelAnimationFrame(frame);
    if (next !== width) frame = requestAnimationFrame(() => (width = next));
  }
  onDestroy(() => cancelAnimationFrame(frame));

  const cols = $derived(columns ? columns(width, gap) : columnsFor(width, minWidth, gap));
  const cell = $derived(width ? (width - gap * (cols - 1)) / cols : minWidth);
  const rowHeight = $derived(Math.ceil(cell * aspect + captionHeight + rowGap));
  const rows = $derived(Math.ceil(items.length / cols));
  // The virtualizer starts with no rows. Reserve the real scroll range before
  // the first layout read on Back, or the browser clamps the page to the intro.
  const height = $derived(rows * rowHeight);

  const virtualizer = createVirtualizer<HTMLElement, HTMLDivElement>({
    count: 0,
    getScrollElement: () => scroller ?? null,
    // Without it the list scrolls the page back to its top when it mounts.
    initialOffset: () => scroller?.scrollTop ?? 0,
    estimateSize: () => rowHeight,
    overscan: 2
  });

  $effect(() => {
    const el = scroller ?? null;
    const size = rowHeight;
    const options = {
      count: rows,
      estimateSize: () => size,
      getScrollElement: () => el,
      scrollMargin: offset,
      // A row aligned to the top leaves a little room below the bar.
      scrollPaddingStart: covered && covered + 20
    };
    untrack(() => {
      $virtualizer.setOptions(options);
      $virtualizer.measure();
    });
  });

  const visible = $derived($virtualizer.getVirtualItems());
  // The tab stop stays on screen and on an item that exists: the last row can be short.
  const stop = $derived.by(() => {
    const first = (visible[0]?.index ?? 0) * cols;
    const end = ((visible.at(-1)?.index ?? 0) + 1) * cols;
    return tabStop(active, first, Math.min(end, items.length));
  });

  /** Scrolls to an item and moves the focus there; the letter index aligns it to the top. */
  export async function focusItem(index: number, align: 'start' | 'auto' = 'start') {
    active = Math.max(0, Math.min(index, items.length - 1));
    const row = Math.floor(active / cols);
    // Back on the first row, the page shows what is above the list again, if both fit.
    if (row === 0 && align === 'auto' && scroller && offset + rowHeight <= scroller.clientHeight) {
      $virtualizer.scrollToOffset(0);
    } else $virtualizer.scrollToIndex(row, { align });
    // The row renders after the scroll event: try for a few frames.
    for (let i = 0; i < 10; i++) {
      await tick();
      const el = box?.querySelector<HTMLElement>(`[data-index="${active}"] [tabindex="0"]`);
      if (el) return el.focus();
      await new Promise((r) => requestAnimationFrame(r));
    }
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.altKey || e.ctrlKey || e.metaKey || !scroller) return;
    const pageRows = Math.floor((scroller.clientHeight - covered) / rowHeight);
    const next = nextIndex(e.key, stop, items.length, cols, pageRows);
    if (next === null) return;
    e.preventDefault();
    focusItem(next, 'auto');
  }

  // A click or another route can focus any item: the keys go on from there.
  function onfocusin(e: FocusEvent) {
    active = focusedIndex(e) ?? active;
  }
</script>

<div class={page ? 'in-page' : 'scroller'} bind:this={box}>
  <div class="measure" aria-hidden="true" bind:clientWidth={null, resize}></div>
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div
    role="list"
    aria-label={label}
    class="inner"
    style:height="{height}px"
    {onkeydown}
    {onfocusin}
  >
    {#each visible as row (row.index)}
      <div
        role="none"
        class="row"
        style:transform="translateY({row.start - $virtualizer.options.scrollMargin}px)"
        style:grid-template-columns="repeat({cols}, minmax(0, 1fr))"
        style:column-gap="{gap}px"
      >
        {#each { length: Math.min(cols, items.length - row.index * cols) }, c (c)}
          {@const i = row.index * cols + c}
          <div role="listitem" aria-setsize={items.length} aria-posinset={i + 1} data-index={i}>
            {@render item(items[i], i === stop ? 0 : -1)}
          </div>
        {/each}
      </div>
    {/each}
  </div>
</div>

<style>
  .scroller {
    height: 100%;
    overflow-y: auto;
    contain: strict;
  }

  /* A scroll lays out the rows alone, not the page around them. */
  .in-page {
    contain: layout;
  }

  .measure {
    height: 0;
  }

  .inner {
    position: relative;
    width: 100%;
  }

  .row {
    position: absolute;
    top: 0;
    left: 0;
    width: 100%;
    display: grid;
  }
</style>
