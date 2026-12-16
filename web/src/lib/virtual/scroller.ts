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
 * `scroller`: now, and after each change of size of what it holds. Returns the function that stops it.
 */
export function followList(
  scroller: HTMLElement,
  list: HTMLElement,
  onchange: (offset: number, height: number) => void
): () => void {
  const measure = () => {
    const top = list.getBoundingClientRect().top - scroller.getBoundingClientRect().top;
    onchange(Math.round(top + scroller.scrollTop), scroller.clientHeight);
  };
  measure();
  const observer = new ResizeObserver(measure);
  for (const el of [scroller, ...scroller.children]) observer.observe(el);
  return () => observer.disconnect();
}
