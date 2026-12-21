<script lang="ts">
  import { can } from '../actions/actions';
  import Icon from '../components/Icon.svelte';
  import Badge from '../components/Badge.svelte';
  import Cover from '../components/Cover.svelte';
  import { m } from '../paraglide/messages';
  import { serverQuery, type Me } from '../shell/session';
  import RuleChips from '../smart/RuleChips.svelte';
  import { playlistCoverUrl } from './cover';
  import CoverDialog from './covers/CoverDialog.svelte';
  import { headMeta } from './page';
  import PlaylistActions from './PlaylistActions.svelte';
  import type { Playlist } from './queries';

  /**
   * The head of a playlist page: the cover, which opens the cover dialog for editors, whose
   * playlist it is, its name, description, tracks and length, and the actions; a smart playlist adds
   * its rules.
   */
  let { playlist, me }: { playlist: Playlist; me: Me | undefined } = $props();

  const server = serverQuery();
  const editable = $derived(
    can(me).contribute && (playlist.mine || (playlist.shared && me?.role === 'admin'))
  );
  let art = $state<HTMLButtonElement>();
  let open = $state(false);
  function changeCover() {
    open = true;
  }
</script>

<svelte:head><title>{m.page_title({ page: playlist.name })}</title></svelte:head>

<section class="head">
  {#if editable}
    <button
      class="art"
      type="button"
      bind:this={art}
      aria-label={m.cover_change()}
      onclick={changeCover}
    >
      <Cover src={playlistCoverUrl(playlist, 512)} seed={playlist.name} />
      <span class="cover-menu"><Icon name="image" /></span>
    </button>
    {#key playlist.id}
      <CoverDialog
        bind:open
        {playlist}
        {me}
        features={server.data?.features}
        returnFocus={() => art}
      />
    {/key}
  {:else}
    <div class="art"><Cover src={playlistCoverUrl(playlist, 512)} seed={playlist.name} /></div>
  {/if}
  <div class="info">
    <p class="kind">
      {playlist.mine ? m.page_playlist() : m.playlist_shared_with_you()}
      {#if playlist.kind === 'smart'}<Badge>{m.playlist_smart()}</Badge>{/if}
    </p>
    <h1 class="page-title" tabindex="-1">{playlist.name}</h1>
    {#if playlist.description}<p class="description">{playlist.description}</p>{/if}
    {#if playlist.smart}<RuleChips smart={playlist.smart} />{/if}
    <p class="meta">{headMeta(playlist)}</p>
    <PlaylistActions {playlist} {me} changeCover={editable ? changeCover : undefined} />
  </div>
</section>

<style>
  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: var(--space-8);
    margin-bottom: var(--space-10);
  }

  .art {
    position: relative;
    flex: none;
    width: min(236px, 100%);
    border-radius: var(--radius-xl);
    box-shadow: var(--shadow-cover);
  }

  button.art {
    border: 0;
    padding: 0;
    cursor: pointer;
    background: none;
    color: var(--text);
  }
  .cover-menu {
    width: 36px;
    height: 36px;
    display: grid;
    place-items: center;
    position: absolute;
    top: 8px;
    right: 8px;
    border-radius: 50%;
    background: rgba(11, 11, 15, 0.72);
  }

  .info {
    display: flex;
    flex: 1 1 320px;
    flex-direction: column;
    gap: var(--space-2);
    min-width: 0;
  }

  .kind {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    margin: 0;
    color: var(--text-muted);
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: var(--tracking-label);
    text-transform: uppercase;
  }

  h1 {
    margin: 0;
    font-size: var(--font-size-h1);
    line-height: 1.05;
    overflow-wrap: anywhere;
  }

  .description {
    max-width: 60ch;
    margin: 0;
    color: var(--text-3);
  }

  .meta {
    margin: 0 0 var(--space-4);
    color: var(--text-muted);
    font-size: var(--font-size-md);
  }
</style>
