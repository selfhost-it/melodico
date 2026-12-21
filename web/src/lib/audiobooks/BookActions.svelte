<script lang="ts">
  import { searchable } from '../openlibrary/openlibrary';
  import Favorite from '../actions/Favorite.svelte';
  import Button from '../components/Button.svelte';
  import DropdownMenu from '../components/DropdownMenu.svelte';
  import { m } from '../paraglide/messages';
  import { meQuery, serverQuery } from '../shell/session';
  import { primaryLabel } from './format';
  import { listen, stateOf } from './listen.svelte';
  import { bookMenu } from './menu';
  import { appBook } from './player.svelte';
  import type { AudiobookDetail } from './types';

  const server = serverQuery();
  let { detail, compact = false }: { detail: AudiobookDetail; compact?: boolean } = $props();
  const me = meQuery();
  const book = $derived(detail.book);
  const playback = $derived(stateOf(book));
  const menu = $derived(
    bookMenu(book, playback, {
      metadata: searchable(me.data, server.data?.features),
      folder: me.data?.role === 'admin' ? detail.folder : null,
      restart: compact ? () => appBook().play(detail, 0) : undefined
    })
  );
</script>

<div class="actions" class:compact>
  <Button
    size="lg"
    data-detail-action="primary"
    variant="primary"
    icon={playback.playing ? 'pause' : 'play'}
    onclick={() => listen(book.id)}
  >
    <span class="label">{primaryLabel(detail, playback)}</span>
  </Button>
  {#if !compact && playback.status === 'in_progress'}
    <Button size="lg" icon="refresh" onclick={() => appBook().play(detail, 0)}>
      {m.book_restart()}
    </Button>
  {/if}
  <span class="control" data-detail-action="favorite">
    <Favorite kind="audiobook" id={book.id} title={book.title} favorite={book.favorite} />
  </span>
  <span class="control" data-detail-action="more">
    <DropdownMenu
      label={m.action_more({ title: book.title })}
      items={menu.items}
      menuLabel={menu.menuLabel}
      width={268}
    />
  </span>
</div>

<style>
  .actions {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 12px;
    margin-top: 6px;
  }
  .actions :global(.btn-lg) {
    max-width: 100%;
    padding-inline: 22px;
    white-space: normal;
  }
  .actions :global(.btn-primary) {
    border: 0;
    padding-inline: 20px 26px;
    gap: 10px;
  }
  .control {
    display: contents;
  }
  .compact {
    flex-wrap: nowrap;
    gap: 6px;
    margin: 0;
  }
  .compact :global(.btn-primary) {
    min-height: 40px;
    padding-inline: 14px 18px;
    font-size: 13px;
  }
  @media (max-width: 600px) {
    .actions:not(.compact) {
      gap: 8px;
    }
    .actions :global(.btn-lg) {
      padding-inline: 14px;
    }
    .compact {
      gap: 0;
    }
    .compact :global(.btn-primary) {
      width: 40px;
      padding: 0;
    }
    .compact .label {
      position: absolute;
      width: 1px;
      height: 1px;
      overflow: hidden;
      clip-path: inset(50%);
    }
  }
</style>
