<script lang="ts">
  import { page } from '$app/state';
  import { createQuery } from '@tanstack/svelte-query';
  import { booksKey, getBook } from '../../../../lib/audiobooks/api';
  import Detail from '../../../../lib/audiobooks/Detail.svelte';
  import { m } from '../../../../lib/paraglide/messages';
  import Page from '../../../../lib/shell/Page.svelte';
  import PageState from '../../../../lib/shell/PageState.svelte';
  import { meQuery } from '../../../../lib/shell/session';
  const id = $derived(Number(page.params.id));
  const me = meQuery();
  const allowed = $derived(me.data?.libraries.includes('audiobooks') ?? false);
  const book = createQuery(() => ({
    queryKey: [...booksKey, id],
    queryFn: () => getBook(id),
    enabled: allowed && Number.isSafeInteger(id) && id > 0
  }));
</script>

{#if allowed && !book.isError && book.data}
  {#key id}<Detail detail={book.data} />{/key}
{:else}
  <Page title={m.page_audiobook()}>
    {#if !allowed}<p>{m.api_forbidden_library()}</p>
    {:else if !Number.isSafeInteger(id) || id <= 0}<p>{m.error_not_found()}</p>
    {:else}
      <PageState error={book.isError} loading={book.isPending} onretry={() => book.refetch()}>
        <p>{m.error_not_found()}</p>
      </PageState>
    {/if}
  </Page>
{/if}
