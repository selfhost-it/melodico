<script lang="ts">
  import EmptyState from '../components/EmptyState.svelte';
  import type { IconName } from '../components/icons';
  import { m } from '../paraglide/messages';
  import Page from './Page.svelte';

  /** A page still to come: its title, and "In costruzione". */
  let { title, icon }: { title: string; icon: IconName } = $props();
</script>

<Page {title}>
  <EmptyState {icon} title={m.wip_title()} description={m.wip_description()} />
</Page>
