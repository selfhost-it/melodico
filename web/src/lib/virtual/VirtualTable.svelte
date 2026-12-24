<script lang="ts" generics="T">
  import { tick, untrack, type Snippet } from 'svelte';
  import { fitColumns } from './fit';
  import { focusedIndex, nextIndex, tabStop } from './keys';
  import { rowWindow } from './rows';
  import { followList, getPageScroller } from './scroller';

  type Column = {
    label: string;
    width: string;
    numeric?: boolean;
    /** The column the rows are sorted by, and how. */
    sort?: 'ascending' | 'descending';
    /** The pixels a column of flexible `width` needs to show; by default its width in pixels. */
    min?: number;
    /** A column that hides when the table is too narrow for every column: the lower, the later. */
    rank?: number;
    /** The label is for screen readers only, as over a column of pictures. */
    hideLabel?: boolean;
  };

  // The padding of a row and the gap between its columns (--space-4 below).
  const PADDING = 16;
  const GAP = 16;
  const pixels = (width: string) => (/^\d+px$/.test(width) ? parseInt(width, 10) : 0);

  /**
   * A table of rows of one height that renders only the rows on screen. In a ListPage it scrolls with the
   * page and its header stays below the bar; else the header stays above the scroll container, which
   * fills the height of the parent. The columns that do not fit its width hide, by
   * `rank`; the snippets get the index of a column in `columns`. Arrows, Page Up/Down, Home and End
   * move the focus between rows (roving tabindex): the cell snippet puts `tabindex` on the controls of
   * a row.
   */
  let {
    rows,
    columns,
    label,
    cell,
    header,
    rowClass,
    onend,
    rowHeight = 56,
    active = $bindable(0)
  }: {
    rows: Pick<readonly T[], 'length' | 'at'>;
    /** Header text and CSS grid track of each column; numeric columns align right. */
    columns: readonly Column[];
    /** The accessible name of the table. */
    label: string;
    cell: Snippet<[row: T, column: number, tabindex: number, index: number]>;
    /** The content of a column header, such as sort buttons; by default its label. */
    header?: Snippet<[column: number]>;
    /** Classes of the row of `row`, such as `selected`. */
    rowClass?: (row: T) => string | undefined;
    /** Called while the last rows are on screen: the time to load more. */
    onend?: () => void;
    rowHeight?: number;
    /** The row that holds the tab stop. */
    active?: number;
  } = $props();

  const page = getPageScroller();
  let box = $state<HTMLDivElement>();
  const scroller = $derived(page ? page.el : box);
  let width = $state(0);
  // Until the table has a width, every column: the first measure follows at once.
  const shown = $derived.by(() => {
    const fits = width
      ? fitColumns(
          columns.map((c) => ({ need: (c.min ?? pixels(c.width)) + GAP, rank: c.rank })),
          width - 2 * PADDING + GAP
        )
      : columns.map(() => true);
    return columns.map((c, i) => ({ c, i })).filter(({ i }) => fits[i]);
  });
  const template = $derived(shown.map(({ c }) => c.width).join(' '));

  let scrollTop = $state(0);
  let boxHeight = $state(0);
  let pageHeight = $state(0);
  const viewport = $derived(page ? pageHeight : boxHeight);
  // In a page: where the rows start in the scroll area, and how much of its top the bar of the page and
  // the header of the table cover.
  let offset = $state(0);
  let headHeight = $state(0);
  const covered = $derived(page ? page.bar + headHeight : 0);
  // Each row rendered costs a fast scroll its update: a few rows above and below the screen suffice.
  const visible = $derived(rowWindow(scrollTop - offset, viewport, rowHeight, rows.length, 3));

  const onscroll = () => (scrollTop = scroller!.scrollTop);
  $effect(() => {
    const el = page?.el;
    if (!el || !box) return;
    scrollTop = el.scrollTop;
    el.addEventListener('scroll', onscroll, { passive: true });
    const stop = followList(el, box, (px, height) => {
      offset = px;
      pageHeight = height;
    });
    return () => {
      el.removeEventListener('scroll', onscroll);
      stop();
    };
  });

  $effect(() => {
    const last = visible.at(-1)?.index;
    if (onend && last !== undefined && last >= rows.length - 50) untrack(onend);
  });
  // The tab stop stays on screen: the active row, else the first one rendered.
  const stop = $derived.by(() => {
    const first = visible[0]?.index ?? 0;
    const last = visible.at(-1)?.index ?? 0;
    return tabStop(active, first, last + 1);
  });

  /** Scrolls to a row and moves the focus there. */
  export async function focusRow(index: number, align: 'start' | 'auto' = 'start') {
    active = Math.max(0, Math.min(index, rows.length - 1));
    if (scroller) {
      const start = offset + active * rowHeight;
      const top = start - covered;
      const bottom = start + rowHeight - scroller.clientHeight;
      // Back on the first row, the page shows what is above the table again, if both fit.
      if (active === 0 && align === 'auto' && bottom <= 0) scroller.scrollTop = 0;
      else if (align === 'start' || top < scroller.scrollTop) scroller.scrollTop = top;
      else if (bottom > scroller.scrollTop) scroller.scrollTop = bottom;
      scrollTop = scroller.scrollTop;
    }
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
    const next = nextIndex(e.key, stop, rows.length, 1, pageRows);
    if (next === null) return;
    e.preventDefault();
    focusRow(next, 'auto');
  }

  // A click or another route can focus any row: the keys go on from there.
  function onfocusin(e: FocusEvent) {
    active = focusedIndex(e) ?? active;
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div
  role="table"
  aria-label={label}
  aria-rowcount={rows.length + 1}
  class="table"
  class:in-page={page}
  style:--columns={template}
  {onkeydown}
  {onfocusin}
>
  <div
    role="rowgroup"
    class="head"
    style:top={page && `${page.bar}px`}
    bind:offsetHeight={headHeight}
  >
    <div role="row" aria-rowindex={1} class="tr">
      {#each shown as { c, i } (c.label)}
        <div role="columnheader" class:numeric={c.numeric} aria-sort={c.sort}>
          {#if header}{@render header(i)}{:else if c.hideLabel}<span class="visually-hidden">
              {c.label}
            </span>{:else}{c.label}{/if}
        </div>
      {/each}
    </div>
  </div>
  <div
    role="rowgroup"
    class={page ? 'rows' : 'scroller'}
    bind:this={box}
    bind:clientHeight={boxHeight}
    bind:clientWidth={width}
    onscroll={page ? undefined : onscroll}
  >
    <div class="inner" style:height="{rows.length * rowHeight}px">
      <!-- Keyed by the row modulo the rows rendered: a row that stays on screen keeps its DOM, and a row
           that comes on screen takes the DOM of one that left instead of new DOM. This keeps a fast scroll
           of heavy rows within a frame. -->
      {#each visible as r (r.index % visible.length)}
        {@const row = rows.at(r.index)!}
        <div
          role="row"
          aria-rowindex={r.index + 2}
          class="tr row {rowClass?.(row) ?? ''}"
          data-index={r.index}
          style:height="{rowHeight}px"
          style:transform="translateY({r.start}px)"
        >
          {#each shown as { c, i } (c.label)}
            <div role="cell" class:numeric={c.numeric}>
              {@render cell(row, i, r.index === stop ? 0 : -1, r.index)}
            </div>
          {/each}
        </div>
      {/each}
    </div>
  </div>
</div>

<style>
  .table {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .tr {
    display: grid;
    grid-template-columns: var(--columns);
    gap: var(--space-4);
    align-items: center;
    padding: 0 var(--space-4);
  }

  /* The same gutter on both: the header columns line up with the rows over the scrollbar. */
  .head,
  .scroller {
    scrollbar-gutter: stable;
  }

  /* Hidden, not scrolling: a header that scrolled sideways would be a region the keys cannot reach. */
  .head {
    overflow: hidden;
  }

  .head .tr {
    min-height: 40px;
    border-bottom: 1px solid var(--white-08);
    color: var(--text-muted);
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: var(--tracking-label);
    text-transform: uppercase;
  }

  .scroller {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    contain: strict;
  }

  /* The rows scroll under the header, which stays below the bar of the page. */
  .in-page .head {
    position: sticky;
    z-index: 1;
    background: var(--bg);
    scrollbar-gutter: auto;
  }

  /* A scroll lays out the rows alone, not the page around them. */
  .rows {
    contain: layout;
  }

  .inner {
    position: relative;
  }

  .row {
    position: absolute;
    top: 0;
    left: 0;
    width: 100%;
    box-sizing: border-box;
    border-radius: var(--radius-md);
  }

  .row:hover,
  .row:focus-within {
    background: var(--white-04);
  }

  [role='cell'],
  [role='columnheader'] {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .numeric {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
</style>
