<script lang="ts">
  import { BitsConfig } from 'bits-ui';
  import { page } from '$app/state';
  import { m } from '../../../../lib/paraglide/messages';
  import PlaylistHead from '../../../../lib/playlists/PlaylistHead.svelte';
  import PlaylistTracks from '../../../../lib/playlists/PlaylistTracks.svelte';
  import { canEditCover, playlistQuery } from '../../../../lib/playlists/queries';
  import Page from '../../../../lib/shell/Page.svelte';
  import PageState from '../../../../lib/shell/PageState.svelte';
  import { meQuery } from '../../../../lib/shell/session';

  /**
   * The page of a playlist: its head and its tracks. A playlist deleted, or no
   * longer shared, is not found.
   */
  const id = $derived(Number(page.params.id));
  const playlist = playlistQuery(() => id);
  const me = meQuery();
  const checking = $derived(me.fetchStatus !== 'idle');
  const editable = $derived(canEditCover(playlist.data, me.data));
</script>

<!-- Without a playlist, the page has only its state to show. -->
{#snippet nothing()}{/snippet}

{#if playlist.data}
  <!-- Cover dialogs and menus share the same access check as the page. -->
  <div id="playlist-detail" hidden={checking} inert={checking}>
    <BitsConfig defaultPortalTo="#playlist-detail">
      {#key editable}
        <PlaylistHead playlist={playlist.data} me={me.data} {editable} />
      {/key}
      <PlaylistTracks playlist={playlist.data} me={me.data} />
    </BitsConfig>
  </div>
{:else}
  <Page title={m.page_playlist()}>
    <PageState
      loading={playlist.isPending}
      error={playlist.isError}
      empty={playlist.data === null}
      emptyIcon="list"
      emptyTitle={m.error_not_found()}
      onretry={() => playlist.refetch()}
      children={nothing}
    />
  </Page>
{/if}
