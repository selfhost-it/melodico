<script lang="ts">
  import { aiAllowed } from '../ai/ai';
  import Badge from '../components/Badge.svelte';
  import Cover from '../components/Cover.svelte';
  import { m } from '../paraglide/messages';
  import { serverQuery, type Me } from '../shell/session';
  import RuleChips from '../smart/RuleChips.svelte';
  import { playlistCoverUrl } from './cover';
  import CoverMenu from './CoverMenu.svelte';
  import { headMeta } from './page';
  import PlaylistActions from './PlaylistActions.svelte';
  import type { Playlist } from './queries';

  /**
   * The head of a playlist page: the cover, with its menu for the owner, whose
   * playlist it is, its name, description, tracks and length, and the actions; a smart playlist adds
   * its rules.
   */
  let { playlist, me }: { playlist: Playlist; me: Me | undefined } = $props();

  const server = serverQuery();
</script>

<svelte:head><title>{m.page_title({ page: playlist.name })}</title></svelte:head>

<section class="head">
  <div class="art">
    <Cover src={playlistCoverUrl(playlist, 512)} seed={playlist.name} />
    {#if playlist.mine}
      <div class="cover-menu">
        <CoverMenu
          id={playlist.id}
          kind={playlist.cover_kind}
          previous={playlist.has_previous}
          ai={aiAllowed(me, server.data?.features) && !!server.data?.features?.ai_cover}
        />
      </div>
    {/if}
  </div>
  <div class="info">
    <p class="kind">
      {playlist.mine ? m.page_playlist() : m.playlist_shared_with_you()}
      {#if playlist.kind === 'smart'}<Badge>{m.playlist_smart()}</Badge>{/if}
    </p>
    <h1 class="page-title" tabindex="-1">{playlist.name}</h1>
    {#if playlist.description}<p class="description">{playlist.description}</p>{/if}
    {#if playlist.smart}<RuleChips smart={playlist.smart} />{/if}
    <p class="meta">{headMeta(playlist)}</p>
    <PlaylistActions {playlist} {me} />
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

  .cover-menu {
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
