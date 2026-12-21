<script lang="ts">
  import { watchClipping } from '../components/clipped';
  import { searchable } from '../openlibrary/openlibrary';
  import Button from '../components/Button.svelte';
  import { openBookMetadata } from '../openlibrary/panel';
  import { can } from '../actions/actions';
  import Rating from '../actions/Rating.svelte';
  import { m } from '../paraglide/messages';
  import { meQuery, serverQuery } from '../shell/session';
  import type { Audiobook } from './types';

  const server = serverQuery();
  let { book }: { book: Audiobook } = $props();
  const me = meQuery();
  let plot: HTMLParagraphElement;
  let expandedPlot = $state<string | null>(null);
  const expanded = $derived(!!book.description && expandedPlot === book.description);
  let long = $state(false);
  let text = $state<HTMLParagraphElement>();
  $effect(() => {
    if (!book.description || !text || expanded) return;
    return watchClipping([text], (value) => (long = value));
  });
</script>

<div class="plot">
  <p class="label" bind:this={plot} tabindex="-1">{m.book_plot()}</p>
  {#if book.description}
    <p bind:this={text} class:collapsed={!expanded}>{book.description}</p>
    {#if long}
      <button
        type="button"
        aria-expanded={expanded}
        onclick={() => (expandedPlot = expanded ? null : book.description)}
      >
        {expanded ? m.book_read_less() : m.book_read_more()}
      </button>
    {/if}
  {:else}
    <p class="empty">{m.book_no_plot()}</p>
    {#if searchable(me.data, server.data?.features)}
      <div class="metadata">
        <Button icon="search" onclick={() => openBookMetadata(book.id, plot)}>
          {m.book_metadata()}
        </Button>
      </div>
    {/if}
  {/if}
  {#if can(me.data).contribute}
    <div class="rating">
      <p class="label">{m.album_your_rating()}</p>
      <Rating
        kind="audiobook"
        id={book.id}
        title={book.title}
        rating={book.rating}
        label={m.book_rating()}
        size={26}
      />
    </div>
  {/if}
</div>

<style>
  .plot,
  .rating {
    display: flex;
    flex-direction: column;
  }
  .plot {
    box-sizing: border-box;
    width: 300px;
    gap: 12px;
    min-width: 0;
    padding: 32px 26px;
    border-left: 1px solid rgba(255, 255, 255, 0.1);
    border-radius: 0 28px 28px 0;
    background: rgba(11, 11, 15, 0.28);
  }
  p {
    margin: 0;
    white-space: pre-line;
  }
  .label {
    color: var(--text-3);
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.1em;
    text-transform: uppercase;
  }
  .collapsed {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 9;
    line-clamp: 9;
    overflow: hidden;
  }
  button {
    align-self: flex-start;
    background: transparent;
    border: 0;
    padding: 0;
    font: inherit;
    font-weight: 600;
    color: var(--accent);
    min-height: 44px;
    cursor: pointer;
  }
  .metadata {
    --control-height: 40px;
  }
  .empty {
    color: var(--text-muted);
  }
  .rating {
    margin-top: auto;
    border-top: 1px solid rgba(255, 255, 255, 0.1);
    padding-top: 14px;
    gap: 4px;
    --control-height: 40px;
  }
  .rating :global(.stars) {
    margin: -6px 0 -10px -10px;
  }
  @container book-hero (width < 1100px) {
    .plot {
      grid-column: 1 / -1;
      width: auto;
      border-left: none;
      border-top: 1px solid rgba(255, 255, 255, 0.1);
      border-radius: 0 0 28px 28px;
    }
  }
  @container book-hero (max-width: 600px) {
    .plot {
      padding: 20px;
    }
  }
</style>
