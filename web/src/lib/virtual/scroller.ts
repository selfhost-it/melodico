import { getContext, setContext } from 'svelte';

/** The one scroll area of a page whose list scrolls with it (shell/ListPage.svelte). */
export type PageScroller = {
  /** The element that scrolls, once it is on the page. */
  readonly el: HTMLElement | undefined;
  /** The height in px of the bar that stays over its top. */
  readonly bar: number;
};

const KEY = Symbol('page scroller');

export const setPageScroller = (scroller: PageScroller) => setContext(KEY, scroller);

/** The scroll area of the page, or undefined where a virtual list scrolls in a box of its own. */
export const getPageScroller = () => getContext<PageScroller | undefined>(KEY);

/**
 * Reports how far below the start of `scroller` the `list` begins, and the height on screen of
 * `scroller`: now, and after the viewport or content above the list changes size.
 */
export function followList(
  scroller: HTMLElement,
  list: HTMLElement,
  onchange: (offset: number, height: number) => void
): () => void {
  let frame = 0;
  const measure = () => {
    frame = 0;
    const top = list.getBoundingClientRect().top - scroller.getBoundingClientRect().top;
    onchange(Math.round(top + scroller.scrollTop), scroller.clientHeight);
  };
  measure();
  const schedule = () => {
    if (!frame) frame = requestAnimationFrame(measure);
  };
  const sizes = new ResizeObserver(schedule);
  // A filter can add or remove a featured section without resizing the intro.
  // Watch direct children along the path to the list, never the rows inside it.
  const sections = new MutationObserver(watch);
  function watch() {
    sizes.disconnect();
    sections.disconnect();
    sizes.observe(scroller);
    for (let el: Element | null = list; el && el !== scroller; el = el.parentElement) {
      if (el.parentElement) sections.observe(el.parentElement, { childList: true });
      // Watching main itself would also report our own row height changes.
      let before = el.previousElementSibling;
      while (before) {
        sizes.observe(before);
        before = before.previousElementSibling;
      }
    }
    schedule();
  }
  watch();
  return () => {
    sections.disconnect();
    sizes.disconnect();
    cancelAnimationFrame(frame);
  };
}
