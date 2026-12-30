<script lang="ts">
  import { page } from '$app/state';
  import { createQuery } from '@tanstack/svelte-query';
  import { can } from '../../../../lib/actions/actions';
  import { shown } from '../../../../lib/actions/userdata.svelte';
  import Details from '../../../../lib/album/Details.svelte';
  import Header from '../../../../lib/album/Header.svelte';
  import Tracks from '../../../../lib/album/Tracks.svelte';
  import Button from '../../../../lib/components/Button.svelte';
  import { api, keys } from '../../../../lib/api';
  import { m } from '../../../../lib/paraglide/messages';
  import { appPlayer } from '../../../../lib/player/app';
  import Page from '../../../../lib/shell/Page.svelte';
  import PageState from '../../../../lib/shell/PageState.svelte';
  import { meQuery } from '../../../../lib/shell/session';

  // The page of an album: its header, its tracks by disc and its details.
  const id = $derived(Number(page.params.id));
  const album = createQuery(() => ({
    queryKey: [...keys.albums, id],
    queryFn: async () => (await api.GET('/api/albums/{id}', { params: { path: { id } } })).data!
  }));

  // A mounted detail page, independent of previews and query prefetches.
  $effect(() => {
    if (Number.isSafeInteger(id) && id > 0) {
      void api.POST('/api/albums/{id}/opened', { params: { path: { id } } }).catch(() => {});
    }
  });

  const me = meQuery();
  /**
   * "Solo da 4 stelle in su": the tracks rated 4 or 5 only. SvelteKit keeps this component from one
   * album to the next, so the filter goes off again with the album.
   */
  let top = $derived.by(() => {
    void id;
    return false;
  });

  // After a navigation the heading shown while the album loads has the focus (routes/+layout.svelte);
  // the album's own heading takes it over when the album arrives, before the other one goes.
  let headingFocused = false;
  $effect.pre(() => {
    if (album.data) headingFocused = !!document.activeElement?.matches('h1.page-title');
  });
  $effect(() => {
    if (album.data && headingFocused) document.querySelector<HTMLElement>('h1.page-title')?.focus();
  });

  /** The tracks of the album in its order, disabled as the user sees them now. */
  const tracks = $derived(
    (album.data?.discs ?? []).flatMap((disc) =>
      disc.tracks.map((t) => ({ ...t, disabled: shown('track', t.id, 'disabled', t.disabled) }))
    )
  );
</script>

{#if !album.data}<Page title={m.page_album()} />{/if}
<PageState
  loading={album.isPending}
  error={!album.data && album.isError}
  onretry={() => void album.refetch()}
>
  {#if album.data}
    <!-- A new album starts in its own order: SvelteKit keeps the page from one album to the next. -->
    {#key id}
      <div class="album">
        <Header album={album.data} onshuffle={() => appPlayer().shuffle(tracks)}>
          {#snippet actions()}
            {#if can(me.data).contribute}
              <Button
                size="lg"
                icon="star"
                class="album-filter"
                aria-pressed={top}
                onclick={() => (top = !top)}
              >
                {m.album_filter_top()}
              </Button>
            {/if}
          {/snippet}
        </Header>
        <Tracks album={album.data} {top} />
        <Details album={album.data} />
      </div>
    {/key}
  {/if}
</PageState>

<style>
  .album :global(.album-filter[aria-pressed='true']) {
    border-color: var(--accent);
    color: var(--accent);
  }

  .album {
    display: flex;
    flex-direction: column;
    gap: var(--space-10);
  }
</style>
