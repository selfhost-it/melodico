<script lang="ts">
  import '../app.css';
  // Picks the language before the first message renders.
  import '../lib/i18n/locale.svelte';
  import { afterNavigate } from '$app/navigation';
  import { QueryClientProvider } from '@tanstack/svelte-query';
  import { tick } from 'svelte';
  import { queryClient } from '../lib/api/queries';
  import type { LayoutProps } from './$types';

  let { children }: LayoutProps = $props();

  // After each navigation the focus goes to the heading of the page (lib/shell/Page.svelte), so a
  // screen reader starts there. The first load leaves it at the top, where the skip link is.
  afterNavigate(({ type, from, to }) => {
    if (type === 'enter') return;
    // An Albums or Tracks control changes the URL while the keyboard stays on the control.
    if (
      type === 'goto' &&
      (from?.route.id === '/(app)/tracks' || from?.route.id === '/(app)/albums') &&
      to?.route.id === from.route.id
    )
      return;
    // Switching settings tabs keeps the keyboard on the tab.
    if (from?.route.id === to?.route.id && document.activeElement?.matches('[role="tab"]')) return;
    const inFolders =
      from?.params?.section?.startsWith('library') && to?.params?.section?.startsWith('library');
    void tick().then(() => {
      const folder = inFolders && document.getElementById('folder-title');
      if (folder) {
        folder.focus({ preventScroll: true });
        const { top, bottom } = folder.getBoundingClientRect();
        if (top < parseFloat(getComputedStyle(folder).scrollMarginTop) || bottom > innerHeight) {
          // The title moves within its header when the folder totals arrive.
          const header = folder.closest('header') ?? folder;
          header.scrollIntoView({ block: 'nearest', inline: 'nearest' });
        }
      } else document.querySelector<HTMLElement>('h1.page-title')?.focus();
    });
  });
</script>

<QueryClientProvider client={queryClient}>
  {@render children()}
</QueryClientProvider>
