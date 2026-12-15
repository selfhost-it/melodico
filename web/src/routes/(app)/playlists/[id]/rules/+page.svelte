<script lang="ts">
  import { page } from '$app/state';
  import { m } from '../../../../../lib/paraglide/messages';
  import { playlistQuery } from '../../../../../lib/playlists/queries';
  import Page from '../../../../../lib/shell/Page.svelte';
  import PageState from '../../../../../lib/shell/PageState.svelte';
  import SmartEditor from '../../../../../lib/smart/SmartEditor.svelte';

  /**
   * "Modifica regole": the rules editor of a smart playlist of the user. Any
   * other playlist is not found here.
   */
  const id = $derived(Number(page.params.id));
  const playlist = playlistQuery(() => id);
  const editable = $derived(
    playlist.data?.mine && playlist.data.kind === 'smart' ? playlist.data : undefined
  );
</script>

{#snippet nothing()}{/snippet}

{#if editable}
  {#key editable.id}<SmartEditor playlist={editable} />{/key}
{:else}
  <Page title={m.page_playlist_rules()}>
    <PageState
      loading={playlist.isPending}
      error={playlist.isError}
      empty={!playlist.isPending && !playlist.isError}
      emptyIcon="list"
      emptyTitle={m.error_not_found()}
      onretry={() => playlist.refetch()}
      children={nothing}
    />
  </Page>
{/if}
