<script lang="ts">
  import { page } from '$app/state';
  import { m } from '../lib/paraglide/messages';
  import Page from '../lib/shell/Page.svelte';

  const message = $derived(page.status === 404 ? m.error_not_found() : m.error_generic());
</script>

<main>
  <Page title={message.replace(/\.$/, '')} heading={String(page.status)}>
    <p>{message}</p>
  </Page>
</main>

<style>
  main {
    max-width: 32rem;
    margin: 0 auto;
    padding: 4rem 2rem;
  }
</style>
