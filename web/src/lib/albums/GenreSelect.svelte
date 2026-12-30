<script lang="ts">
  import { Select } from 'bits-ui';
  import Icon from '../components/Icon.svelte';
  import { formatNumber } from '../i18n/format';
  import { m } from '../paraglide/messages';
  import { getLocale } from '../paraglide/runtime';

  type Genre = { id: number; name: string; album_count: number };

  let {
    genres,
    genre,
    total,
    onpick
  }: {
    genres: Genre[];
    genre?: Genre;
    total?: number;
    onpick: (id?: number) => void;
  } = $props();

  const items = $derived.by(() => {
    const { compare } = new Intl.Collator(getLocale());
    return [
      { value: 'all', label: m.albums_genre_all(), count: total },
      ...genres
        .slice()
        .sort((a, b) => compare(a.name, b.name))
        .map((g) => ({ value: String(g.id), label: g.name, count: g.album_count }))
    ];
  });
  let open = $state(false);
  // Deselecting in the menu means confirming the current filter again.
  // Keep the controlled value and let the page return to its first album.
  function pick(value: string) {
    open = false;
    onpick(value === '' ? genre?.id : value === 'all' ? undefined : Number(value));
  }

  const selected = $derived(genre?.name ?? m.albums_genre_all());
  const count = $derived(genre && formatNumber(genre.album_count));
</script>

{#if genres.length}
  <Select.Root
    type="single"
    {items}
    allowDeselect
    bind:open
    bind:value={() => String(genre?.id ?? 'all'), pick}
    scrollAlignment="center"
  >
    <Select.Trigger
      class="btn btn-secondary select genre-choice"
      data-active={!!genre}
      aria-label={[m.list_genre(), selected, count].filter(Boolean).join(' ')}
    >
      <span class="label">{m.list_genre()}</span>
      {#if !genre}<span class="short">{m.albums_genre()}</span>{/if}
      <span class="name" class:all={!genre}>{selected}</span>
      {#if count}<span class="count num">{count}</span>{/if}
      <Icon name="chevron-down" size={16} />
    </Select.Trigger>
    <Select.Portal>
      <Select.Content class="menu genre-menu" align="end" sideOffset={8} collisionPadding={8}>
        <Select.Viewport class="genre-viewport">
          {#each items as item (item.value)}
            <Select.Item
              tabindex={item.value === String(genre?.id ?? 'all') ? 0 : -1}
              class="menu-item"
              value={item.value}
              label={item.label}
            >
              {#snippet children({ selected })}
                <span class="menu-text">{item.label}</span>
                {#if item.count !== undefined}<span class="menu-hint num">
                    {formatNumber(item.count)}
                  </span>{/if}
                {#if selected}<Icon name="check" size={16} />{/if}
              {/snippet}
            </Select.Item>
          {/each}
        </Select.Viewport>
      </Select.Content>
    </Select.Portal>
  </Select.Root>
{/if}

<style>
  :global(.genre-choice.btn) {
    max-width: 280px;
    min-width: 0;
    margin-left: auto;
  }
  :global(.genre-choice[data-active='true'].btn.btn-secondary) {
    background: var(--text);
    color: var(--bg);
  }
  :global(.genre-choice svg) {
    flex: none;
  }
  .label {
    color: var(--text-muted);
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .name:not(.all) {
    font-weight: 600;
  }
  :global(.genre-choice[data-active='true']) .label,
  .count {
    color: var(--surface-track);
  }
  .short {
    display: none;
  }
  @media (max-width: 1280px) {
    .short {
      display: inline;
    }
    .all,
    .label {
      display: none;
    }
  }
  :global(.genre-viewport) {
    max-height: min(406px, calc(var(--bits-select-content-available-height) - 14px));
    overscroll-behavior: contain;
  }
  :global(.genre-viewport .menu-item) {
    box-sizing: border-box;
  }
  :global(.genre-viewport .menu-item:first-child) {
    position: sticky;
    top: 0;
    z-index: 1;
    background-color: var(--surface-menu);
    border-bottom: 1px solid var(--white-08);
  }
  :global(.genre-viewport .menu-item:first-child[data-highlighted]) {
    box-shadow: inset 0 0 0 50px var(--white-07);
  }
</style>
