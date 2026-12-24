import type { Page } from '@playwright/test';

/**
 * Measure one flick and jumps across each virtual list. For Tracks, follow the growing
 * table to its last page first, under the same observer as the scroll back through it.
 */
export function longTasks(page: Page, trackCount?: number): Promise<number[]> {
  return page.evaluate(async (total) => {
    const tasks: number[] = [];
    const observer = new PerformanceObserver((list) => {
      for (const e of list.getEntries()) tasks.push(e.duration);
    });
    observer.observe({ type: 'longtask' });
    const frame = () => new Promise((r) => requestAnimationFrame(r));
    try {
      const scrollers =
        total === undefined
          ? document.querySelectorAll<HTMLElement>('.scroller, .content:has(.list-page)')
          : [document.querySelector<HTMLElement>('.scroller')!];
      if (!scrollers.length) throw new Error('No virtual list to measure');
      for (const scroller of scrollers) {
        if (total !== undefined) {
          const table = document.querySelector('[role="table"]')!;
          const until = performance.now() + 90_000;
          while (table.getAttribute('aria-rowcount') !== String(total + 1)) {
            if (performance.now() > until) throw new Error('the 200 pages did not load in 90 s');
            scroller.scrollTop = scroller.scrollHeight;
            await frame();
          }
          scroller.scrollTop = 0;
          await frame();
        }
        for (let i = 0; i < 120; i++) {
          scroller.scrollTop += 900;
          await frame();
        }
        for (const f of [0.25, 0.5, 0.75, 1, 0]) {
          scroller.scrollTop = f * scroller.scrollHeight;
          await frame();
          await frame();
        }
      }
      await new Promise((r) => setTimeout(r, 200));
      return tasks;
    } finally {
      observer.disconnect();
    }
  }, trackCount);
}
