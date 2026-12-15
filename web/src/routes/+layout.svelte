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
  afterNavigate(({ type }) => {
    if (type === 'enter') return;
    void tick().then(() => document.querySelector<HTMLElement>('h1.page-title')?.focus());
  });
</script>

<QueryClientProvider client={queryClient}>
  {@render children()}
</QueryClientProvider>
