<script lang="ts">
  import { createQuery } from '@tanstack/svelte-query';
  import { catalogue, booksKey } from '../../../lib/audiobooks/api';
  import Library from '../../../lib/audiobooks/Library.svelte';
  import { m } from '../../../lib/paraglide/messages';
  import Page from '../../../lib/shell/Page.svelte';
  import PageState from '../../../lib/shell/PageState.svelte';
  import { meQuery } from '../../../lib/shell/session';
  const me = meQuery();
  const allowed = $derived(me.data?.libraries.includes('audiobooks') ?? false);
  const books = createQuery(() => ({
    queryKey: [...booksKey, 'catalogue'],
    queryFn: ({ signal }) => catalogue(signal),
    enabled: allowed
  }));
</script>

<Page title={m.nav_audiobooks()}>
  {#if allowed}
    <PageState error={books.isError} loading={books.isPending} onretry={() => books.refetch()}>
      {#if books.data}<Library books={books.data} />{/if}
    </PageState>
  {:else}<p>{m.api_forbidden_library()}</p>{/if}
</Page>
