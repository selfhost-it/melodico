<script lang="ts">
  import { searchable } from '../openlibrary/openlibrary';
  import { meQuery, serverQuery } from '../shell/session';
  import Icon from '../components/Icon.svelte';
  import { formatDuration, formatNumber } from '../i18n/format';
  import { m } from '../paraglide/messages';
  import AlphabetIndex from '../virtual/AlphabetIndex.svelte';
  import { firstIndexByLetter } from '../virtual/letters';
  import VirtualGrid from '../virtual/VirtualGrid.svelte';
  import VirtualTable from '../virtual/VirtualTable.svelte';
  import AuthorCard from './AuthorCard.svelte';
  import AuthorPortrait from './AuthorPortrait.svelte';
  import type { Author } from './authors';
  import { authorHref, playback } from './playback';

  let {
    authors,
    view,
    byName
  }: {
    authors: Author[];
    view: 'grid' | 'list';
    byName: boolean;
  } = $props();

  const me = meQuery();
  const server = serverQuery();
  const metadata = $derived(searchable(me.data, server.data?.features));

  let grid: { focusItem(index: number): Promise<void> } | undefined = $state();
  let table: { focusRow(index: number): Promise<void> } | undefined = $state();
  let active = $state(0);
  const first = $derived(firstIndexByLetter(authors.map((a) => a.sortName)));
  const columns = $derived([
    { label: m.authors_column_photo(), width: '48px', hideLabel: true },
    { label: m.authors_column_author(), width: 'minmax(0, 1.4fr)', min: 140 },
    { label: m.authors_column_genre(), width: 'minmax(0, 120px)', min: 80, rank: 4 },
    { label: m.authors_column_books(), width: '80px', numeric: true, rank: 1 },
    { label: m.authors_column_duration(), width: '110px', numeric: true, rank: 3 },
    { label: m.authors_column_listened(), width: '180px', rank: 2 }
  ]);
</script>

<div class="with-index">
  <div class="box">
    {#if view === 'grid'}
      <VirtualGrid
        bind:this={grid}
        bind:active
        items={authors}
        label={m.nav_authors()}
        minWidth={176}
        gap={20}
        rowGap={24}
        aspect={1.25}
        captionHeight={48}
      >
        {#snippet item(author, tabindex)}
          <AuthorCard
            {metadata}
            {author}
            {tabindex}
            letter={byName && authors[first.get(author.letter)!] === author
              ? author.letter
              : undefined}
          />
        {/snippet}
      </VirtualGrid>
    {:else}
      <VirtualTable
        bind:this={table}
        bind:active
        rows={authors}
        {columns}
        label={m.nav_authors()}
        rowHeight={64}
      >
        {#snippet cell(author, column, tabindex)}
          {#if column === 0}
            {@const play = playback(author)}
            <span class="avatar">
              <AuthorPortrait {author} size={64} />
              <button type="button" aria-label={play.playLabel} onclick={play.onplay} {tabindex}>
                <Icon name={play.playing ? 'pause' : 'play'} size={16} />
              </button>
            </span>
          {:else if column === 1}
            <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- authorHref resolves the base -->
            <a href={authorHref(author.id)} {tabindex}>{author.name}</a>
            {#if !author.image}<span class="no-photo">{m.author_no_photo()}</span>{/if}
          {:else if column === 2}
            {author.genres.join(' · ')}
          {:else if column === 3}
            {formatNumber(author.books.length)}
          {:else if column === 4}
            {formatDuration(author.durationMs / 1000)}
          {:else}
            {@const percent = author.durationMs
              ? Math.round((100 * author.listenedMs) / author.durationMs)
              : 0}
            <span class="listened num">
              <span class="track" aria-hidden="true"><span style:width="{percent}%"></span></span>
              {formatNumber(percent)}%
            </span>
          {/if}
        {/snippet}
      </VirtualTable>
    {/if}
  </div>
  {#if byName}
    <AlphabetIndex
      {first}
      current={authors[active]?.letter}
      label={m.authors_letters()}
      emptyLabel={m.authors_letter_empty()}
      onpick={(index) => (view === 'grid' ? grid?.focusItem(index) : table?.focusRow(index))}
    />
  {/if}
</div>

<style>
  .with-index {
    display: flex;
    gap: var(--space-5);
    align-items: flex-start;
  }

  .box {
    flex: 1;
    min-width: 0;
  }

  .avatar {
    position: relative;
    display: block;
    width: 48px;
    height: 48px;
    border-radius: 50%;
    overflow: hidden;
  }

  button {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    border: 0;
    border-radius: 50%;
    background: rgba(11, 11, 15, 0.6);
    color: var(--text);
    cursor: pointer;
    opacity: 0;
  }

  :global([role='row']:hover) button,
  button:focus-visible {
    opacity: 1;
  }

  @media (hover: none) {
    button {
      opacity: 1;
    }
  }

  a {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
    font-size: var(--font-size-lg);
    font-weight: 600;
  }

  .no-photo {
    display: block;
    color: var(--text-subtle);
    font-size: var(--font-size-sm);
  }

  .listened {
    display: flex;
    align-items: center;
    gap: 10px;
    color: var(--text-muted);
    font-size: var(--font-size-sm);
  }

  .track {
    flex: 1;
    height: 3px;
    border-radius: 3px;
    background: var(--white-12);
  }

  .track span {
    display: block;
    height: 100%;
    border-radius: inherit;
    background: var(--accent);
  }
</style>
