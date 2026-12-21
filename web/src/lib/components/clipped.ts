/** Showing an expander can change the height of an observed ancestor. Update
 * outside the layout pass and cancel the measurement if the view disappears. */
export function watchClipping(elements: Element[], update: (clipped: boolean) => void) {
  let frame = 0;
  const observer = new ResizeObserver(() => {
    cancelAnimationFrame(frame);
    frame = requestAnimationFrame(() => {
      update(elements.some((el) => el.scrollHeight > el.clientHeight + 1));
    });
  });
  for (const element of elements) observer.observe(element);
  return () => {
    observer.disconnect();
    cancelAnimationFrame(frame);
  };
}
