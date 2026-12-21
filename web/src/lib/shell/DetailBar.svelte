<script lang="ts">
  import type { Snippet } from 'svelte';
  import { nextShown } from './detail-bar';
  import { getTopBarHeight } from './topbar';

  /** Place directly before the watched header. Mark corresponding controls in both
   * places with the same data-detail-action, on the button or its wrapper. */
  let {
    watch,
    shown = $bindable(false),
    title,
    subtitle,
    image,
    children
  }: {
    watch: HTMLElement | undefined;
    shown?: boolean;
    title: string;
    subtitle: string;
    image: Snippet;
    children: Snippet;
  } = $props();

  let bar: HTMLDivElement;
  const top = getTopBarHeight();

  $effect(() => {
    if (!watch) return;
    const header = watch;
    const edge = top?.() ?? 0;
    let frame = 0;
    function measure() {
      frame = 0;
      const visible = nextShown(header.getBoundingClientRect().bottom, edge, shown);
      if (shown && !visible && bar.contains(document.activeElement)) {
        const name =
          document.activeElement?.closest<HTMLElement>('[data-detail-action]')?.dataset
            .detailAction;
        const target =
          name && header.querySelector<HTMLElement>(`[data-detail-action="${CSS.escape(name)}"]`);
        if (target) {
          const control = target.matches('button, a')
            ? target
            : target.querySelector<HTMLElement>('button, a');
          control?.focus({ preventScroll: true });
        }
      }
      shown = visible;
    }
    function schedule() {
      if (!frame) frame = requestAnimationFrame(measure);
    }
    const observer = new ResizeObserver(schedule);
    observer.observe(header);
    window.addEventListener('scroll', schedule, { passive: true });
    window.addEventListener('resize', schedule, { passive: true });
    schedule();
    return () => {
      observer.disconnect();
      window.removeEventListener('scroll', schedule);
      window.removeEventListener('resize', schedule);
      cancelAnimationFrame(frame);
    };
  });
</script>

<div class="detail-bar" class:shown bind:this={bar} inert={!shown}>
  <div class="image" aria-hidden="true">{@render image()}</div>
  <div class="text" aria-hidden="true">
    <strong>{title}</strong>
    <span>{subtitle}</span>
  </div>
  {@render children()}
</div>

<style>
  .detail-bar {
    /* Its own controls are already visible. The page's focus margin would scroll them again. */
    --covered: 0px;
    position: sticky;
    top: var(--topbar-height);
    z-index: 20;
    height: 64px;
    box-sizing: border-box;
    margin: 0 -40px -64px;
    padding: 0 40px;
    display: flex;
    align-items: center;
    gap: 12px;
    border-bottom: 1px solid var(--white-12);
    background: rgba(11, 11, 15, 0.86);
    backdrop-filter: blur(16px) saturate(140%);
    box-shadow: var(--shadow-cover);
    opacity: 0;
    visibility: hidden;
    transform: translateY(-8px);
    transition:
      opacity 0.16s var(--ease-out),
      transform 0.16s var(--ease-out),
      visibility 0s 0.16s;
  }
  .shown {
    opacity: 1;
    visibility: visible;
    transform: none;
    transition:
      opacity 0.22s var(--ease-out),
      transform 0.22s var(--ease-out);
  }
  :global(main:has(.detail-bar.shown)) {
    --covered: calc(var(--topbar-height) + 64px);
  }
  .image {
    flex: none;
  }
  .text {
    min-width: 0;
    flex: 1;
    font-size: 12px;
    color: var(--text-muted);
  }
  strong,
  span {
    display: block;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  strong {
    color: var(--text);
    font-size: 15px;
    font-weight: 600;
  }
  @media (max-width: 800px) {
    .detail-bar {
      margin-inline: -16px;
      padding-inline: 16px;
      gap: 8px;
    }
  }
</style>
