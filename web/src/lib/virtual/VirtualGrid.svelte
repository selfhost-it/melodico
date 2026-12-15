<script lang="ts" generics="T">
  import { createVirtualizer } from '@tanstack/svelte-virtual';
  import { tick, untrack, type Snippet } from 'svelte';
  import { columnsFor } from './grid';
  import { focusedIndex, nextIndex, tabStop } from './keys';

  /**
   * A responsive grid of square covers with captions that renders only the rows on screen, in its own
   * scroll container: give it a height. Arrows, Page Up/Down, Home and End move the focus (roving
   * tabindex): the item snippet puts `tabindex` on its controls.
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

  let scroller = $state<HTMLDivElement>();
  let width = $state(0);
  const cols = $derived(columns ? columns(width, gap) : columnsFor(width, minWidth, gap));
  const cell = $derived(width ? (width - gap * (cols - 1)) / cols : minWidth);
  const rowHeight = $derived(Math.ceil(cell * aspect + captionHeight + rowGap));
  const rows = $derived(Math.ceil(items.length / cols));

  const virtualizer = createVirtualizer<HTMLDivElement, HTMLDivElement>({
    count: 0,
    getScrollElement: () => scroller ?? null,
    estimateSize: () => rowHeight,
    overscan: 2
  });

  $effect(() => {
    const options = { count: rows, estimateSize: () => rowHeight };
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
    $virtualizer.scrollToIndex(Math.floor(active / cols), { align });
    // The row renders after the scroll event: try for a few frames.
    for (let i = 0; i < 10; i++) {
      await tick();
      const el = scroller?.querySelector<HTMLElement>(`[data-index="${active}"] [tabindex="0"]`);
      if (el) return el.focus();
      await new Promise((r) => requestAnimationFrame(r));
    }
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.altKey || e.ctrlKey || e.metaKey || !scroller) return;
    const pageRows = Math.floor(scroller.clientHeight / rowHeight);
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

<div class="scroller" bind:this={scroller} bind:clientWidth={width}>
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div
    role="list"
    aria-label={label}
    class="inner"
    style:height="{$virtualizer.getTotalSize()}px"
    {onkeydown}
    {onfocusin}
  >
    {#each visible as row (row.index)}
      <div
        role="none"
        class="row"
        style:transform="translateY({row.start}px)"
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
