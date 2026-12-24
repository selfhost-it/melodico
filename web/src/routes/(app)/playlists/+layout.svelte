<script lang="ts">
  import { m } from '../../../lib/paraglide/messages';
  import Page from '../../../lib/shell/Page.svelte';
  import PageState from '../../../lib/shell/PageState.svelte';
  import { meQuery } from '../../../lib/shell/session';
  import type { LayoutProps } from './$types';

  let { children }: LayoutProps = $props();
  const me = meQuery();
</script>

{#snippet nothing()}{/snippet}

<!-- Revocation resets the playlist queries. Only mount them with access. -->
{#if me.isSuccess && me.data.libraries.includes('music')}
  {@render children()}
{:else}
  <Page title={m.page_playlist()}>
    <PageState
      loading={me.isPending}
      error={me.isError}
      empty
      emptyTitle={m.api_forbidden_library()}
      onretry={() => me.refetch()}
      children={nothing}
    />
  </Page>
{/if}
