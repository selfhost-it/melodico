import type { Page } from '@playwright/test';

/**
 * The durations of the long tasks (Chromium) of one scroll through every virtual list of `page`, or
 * through the page that scrolls with its list: a fast flick down, then jumps across the whole list.
 */
export function longTasks(page: Page): Promise<number[]> {
  return page.evaluate(async () => {
    const tasks: number[] = [];
    const observer = new PerformanceObserver((list) => {
      for (const e of list.getEntries()) tasks.push(e.duration);
    });
    observer.observe({ type: 'longtask' });
    const frame = () => new Promise((r) => requestAnimationFrame(r));
    for (const scroller of document.querySelectorAll<HTMLElement>(
      '.scroller, .content:has(.list-page)'
    )) {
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
    observer.disconnect();
    return tasks;
  });
}
