<script lang="ts">
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { createQuery, keepPreviousData } from '@tanstack/svelte-query';
  import { Dialog } from 'bits-ui';
  import { api, keys } from '../api';
  import Cover from '../components/Cover.svelte';
  import Icon from '../components/Icon.svelte';
  import { m } from '../paraglide/messages';
  import { meQuery } from '../shell/session';
  import { playback } from './play';
  import { loadRecent, remember, saveRecent } from './recent';
  import { groups, move, type Item } from './results';

  /**
   * The search palette: a modal dialog with a combobox of ARIA 1.2. It searches as the user
   * types, after 150 ms, and lists the results by kind; with nothing typed it lists the recent searches.
   * ↑/↓ choose, Enter opens, Shift+Enter plays.
   */
  let { open = $bindable(false) }: { open?: boolean } = $props();

  /** Items per kind. */
  const LIMIT = 5;
  const DEBOUNCE = 150;

  const me = meQuery();
  const user = $derived(me.data?.id ?? 0);

  let query = $state('');
  let term = $state('');
  let recent = $state<string[]>([]);
  let active = $state(0);

  $effect(() => {
    const q = query.trim();
    const timer = setTimeout(() => (term = q), DEBOUNCE);
    return () => clearTimeout(timer);
  });

  $effect(() => {
    if (open) {
      recent = loadRecent(user);
      query = '';
      term = '';
    }
  });

  const search = createQuery(() => ({
    queryKey: [...keys.search, term],
    queryFn: async ({ signal }) =>
      (await api.GET('/api/search', { params: { query: { q: term, limit: LIMIT } }, signal }))
        .data!,
    enabled: term !== '',
    placeholderData: keepPreviousData
  }));

  const typed = $derived(query.trim() !== '');
  const found = $derived(typed && search.data ? groups(search.data) : []);
  const options = $derived(typed ? found.flatMap((g) => g.items) : []);
  const count = $derived(typed ? options.length : recent.length);
  // Enter acts only on the results of the text in the field, never on an earlier search still on screen.
  const current = $derived(!typed || (term === query.trim() && !search.isPlaceholderData));
  const empty = $derived(
    typed && term !== '' && search.isSuccess && !search.isPlaceholderData && count === 0
  );

  // The first option is active after every change of the list.
  $effect(() => {
    void count;
    void search.data;
    active = 0;
  });

  const titles = {
    album: () => m.nav_albums(),
    artist: () => m.nav_artists(),
    track: () => m.nav_tracks(),
    playlist: () => m.nav_playlists()
  };

  const optionId = (index: number) => `palette-option-${index}`;

  function openItem(item: Item) {
    const id = String(item.target);
    if (item.kind === 'artist') void goto(resolve('/(app)/artists/[id]', { id }));
    else if (item.kind === 'playlist') void goto(resolve('/(app)/playlists/[id]', { id }));
    else void goto(resolve('/(app)/albums/[id]', { id }));
  }

  function choose(index: number, play: boolean) {
    if (!typed) {
      query = recent[index] ?? query;
      return;
    }
    const item = options[index];
    if (!item) return;
    recent = remember(recent, query);
    saveRecent(user, recent);
    open = false;
    if (play && playback.play) playback.play(item);
    else openItem(item);
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      active = move(active, event.key === 'ArrowDown' ? 1 : -1, count);
      document.getElementById(optionId(active))?.scrollIntoView({ block: 'nearest' });
    } else if (event.key === 'Enter' && count > 0 && current) {
      event.preventDefault();
      choose(active, event.shiftKey);
    }
  }

  function detail(item: Item): string {
    if (item.kind === 'artist') return m.albums_count({ count: item.albums ?? 0 });
    return item.detail.filter(Boolean).join(' · ');
  }
</script>

<Dialog.Root bind:open>
  <Dialog.Portal>
    <Dialog.Overlay class="dialog-overlay" />
    <Dialog.Content class="palette">
      <Dialog.Title class="visually-hidden">{m.search_label()}</Dialog.Title>
      <div class="field">
        <Icon name="search" size={18} />
        <input
          type="text"
          role="combobox"
          aria-label={m.search_label()}
          aria-autocomplete="list"
          aria-expanded={count > 0}
          aria-controls={count > 0 ? 'palette-list' : undefined}
          aria-activedescendant={count > 0 ? optionId(active) : undefined}
          placeholder={m.search_placeholder()}
          autocomplete="off"
          spellcheck="false"
          bind:value={query}
          {onkeydown}
        />
        <kbd aria-hidden="true">{m.search_escape()}</kbd>
      </div>
      {#if count > 0}
        <div id="palette-list" class="list" role="listbox" aria-label={m.search_results()}>
          {#if typed}
            {#each found as group (group.kind)}
              <div role="group" aria-labelledby="palette-group-{group.kind}">
                <div id="palette-group-{group.kind}" class="group" aria-hidden="true">
                  {titles[group.kind]()}
                </div>
                {#each group.items as item (item.kind + item.id)}
                  {@const index = options.indexOf(item)}
                  <!-- The combobox field handles the keys of the options (aria-activedescendant). -->
                  <!-- svelte-ignore a11y_click_events_have_key_events -->
                  <div
                    id={optionId(index)}
                    class="option"
                    role="option"
                    tabindex="-1"
                    aria-selected={index === active}
                    onpointermove={() => (active = index)}
                    onmousedown={(event) => event.preventDefault()}
                    onclick={(event) => choose(index, event.shiftKey)}
                  >
                    <span class="cover" class:round={item.kind === 'artist'}>
                      <Cover src={item.cover} seed={item.kind + item.id} />
                    </span>
                    <span class="text">
                      <span class="title">{item.title}</span>
                      <span class="detail">{detail(item)}</span>
                    </span>
                  </div>
                {/each}
              </div>
            {/each}
          {:else}
            <div role="group" aria-labelledby="palette-group-recent">
              <div id="palette-group-recent" class="group" aria-hidden="true">
                {m.search_recent()}
              </div>
              {#each recent as text, index (text)}
                <!-- svelte-ignore a11y_click_events_have_key_events -->
                <div
                  id={optionId(index)}
                  class="option"
                  role="option"
                  tabindex="-1"
                  aria-selected={index === active}
                  onpointermove={() => (active = index)}
                  onmousedown={(event) => event.preventDefault()}
                  onclick={() => choose(index, false)}
                >
                  <Icon name="search" size={18} />
                  <span class="title">{text}</span>
                </div>
              {/each}
            </div>
          {/if}
        </div>
      {/if}
      <p class="status" role="status">{empty ? m.search_empty() : ''}</p>
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>

<style>
  :global(.palette) {
    position: fixed;
    z-index: 41;
    top: 12vh;
    left: 50%;
    transform: translateX(-50%);
    display: flex;
    flex-direction: column;
    box-sizing: border-box;
    width: min(640px, calc(100% - 32px));
    max-height: 76vh;
    border: 1px solid var(--white-12);
    border-radius: var(--radius-dialog);
    background: var(--surface-dialog);
    box-shadow: var(--shadow-dialog);
    overflow: hidden;
  }

  .field {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 0 18px;
    border-bottom: 1px solid var(--white-08);
    color: var(--text-muted);
  }

  input {
    flex: 1;
    min-width: 0;
    height: 56px;
    border: 0;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: var(--font-size-base);
    outline: none;
  }

  input::placeholder {
    color: var(--text-muted);
  }

  .field:focus-within {
    box-shadow: inset 0 -2px 0 var(--focus);
  }

  kbd {
    padding: 3px 8px;
    border-radius: var(--radius-sm);
    background: var(--white-08);
    color: var(--text-3);
    font-family: var(--font-ui);
    font-size: var(--font-size-xs);
    font-weight: 600;
  }

  .list {
    overflow-y: auto;
    padding: 8px;
  }

  .group {
    padding: 10px 10px 6px;
    color: var(--text-subtle);
    font-size: var(--font-size-sm);
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }

  .option {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 8px 10px;
    border-radius: var(--radius-lg);
    color: var(--text-2);
    cursor: pointer;
  }

  .option[aria-selected='true'] {
    background: var(--white-07);
    color: var(--text);
  }

  .cover {
    flex: none;
    width: 40px;
  }

  .cover :global(.cover) {
    border-radius: var(--radius-md);
  }

  .cover.round :global(.cover) {
    border-radius: 50%;
  }

  .text {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .title,
  .detail {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .detail {
    color: var(--text-subtle);
    font-size: var(--font-size-md);
  }

  .status {
    margin: 0;
    color: var(--text-muted);
    font-size: var(--font-size-md);
  }

  .status:not(:empty) {
    padding: 18px;
  }
</style>
