<script lang="ts">
  import { diagnostics } from '../diagnostics/session.svelte';
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { page } from '$app/state';
  import { search } from '../audiobooks/listen.svelte';
  import { appBook } from '../audiobooks/player.svelte';
  import SearchField from '../components/SearchField.svelte';
  import Icon from '../components/Icon.svelte';
  import { m } from '../paraglide/messages';
  import Island from '../player/island/Island.svelte';
  import Shortcuts from '../player/Shortcuts.svelte';
  import Palette from '../search/Palette.svelte';

  /**
   * The top bar: back and forward, the search of the library and, on the right, the
   * player island with its keyboard shortcuts. On narrow screens it opens the sidebar as a drawer.
   */
  let { ondrawer, height = $bindable(0) }: { ondrawer: () => void; height?: number } = $props();

  const authors = $derived(page.route.id === '/(app)/authors');
  const detail = $derived(
    page.route.id === '/(app)/authors/[id]' || page.route.id === '/(app)/audiobooks/[id]'
  );
  const books = $derived(detail || authors || page.route.id === '/(app)/audiobooks');
  const bookSearch = $derived(authors ? m.authors_search() : m.book_search());
  let palette = $state(false);
  const mac = typeof navigator !== 'undefined' && /Mac|iPhone|iPad/.test(navigator.platform);

  // ⌘K / Ctrl+K focuses the local search field or opens the search palette.
  function shortcut(event: KeyboardEvent) {
    if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'k') {
      event.preventDefault();
      if (books) document.getElementById('book-search')?.focus();
      else palette = true;
    }
  }
</script>

<svelte:window onkeydown={shortcut} />

<header class="topbar" class:reading={!!appBook().detail} bind:offsetHeight={height}>
  <button
    type="button"
    class="btn btn-icon drawer-button"
    aria-label={m.nav_open()}
    title={m.nav_open()}
    onclick={ondrawer}
  >
    <Icon name="menu" />
  </button>
  <div class="history">
    <button
      type="button"
      class="btn btn-icon"
      aria-label={m.top_back()}
      title={m.top_back()}
      onclick={() => history.back()}
    >
      <Icon name="chevron-left" />
    </button>
    <button
      type="button"
      class="btn btn-icon"
      aria-label={m.top_forward()}
      title={m.top_forward()}
      onclick={() => history.forward()}
    >
      <Icon name="chevron-right" />
    </button>
  </div>
  {#if books}
    <div class="book-search">
      <SearchField
        id="book-search"
        bind:value={search.value}
        shortcut={detail ? (mac ? m.search_shortcut_mac() : m.search_shortcut()) : undefined}
        oninput={() => {
          if (detail)
            void goto(resolve('/(app)/audiobooks')).then(() =>
              document.getElementById('book-search')?.focus()
            );
        }}
        label={bookSearch}
        placeholder={bookSearch}
      />
    </div>
  {:else}
    <!-- The search pill of the design opens the palette. -->
    <button
      type="button"
      class="search"
      aria-haspopup="dialog"
      aria-keyshortcuts="Meta+K Control+K"
      onclick={() => (palette = true)}
    >
      <Icon name="search" size={18} />
      <span class="placeholder">{m.search_placeholder()}</span>
      <kbd aria-hidden="true">{mac ? m.search_shortcut_mac() : m.search_shortcut()}</kbd>
    </button>
  {/if}
  {#if diagnostics.running || diagnostics.result}
    {@const label = diagnostics.running ? m.diagnostics_active() : m.diagnostics_ready()}
    <button
      class="btn btn-secondary diagnostics-status"
      type="button"
      aria-label={label}
      title={label}
      aria-haspopup="dialog"
      onclick={() => (diagnostics.open = true)}
    >
      <Icon name={diagnostics.running ? 'activity' : 'file'} size={18} /><span>{label}</span>
    </button>
  {/if}
  <div class="island"><Island /></div>
</header>
<Palette bind:open={palette} />
<Shortcuts />

<style>
  .topbar {
    position: sticky;
    z-index: 25;
    top: 0;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 20px 40px var(--space-2);
    background: var(--bg);
  }

  .drawer-button {
    display: none;
  }

  .history {
    display: flex;
    gap: 4px;
    color: var(--text-3);
  }

  .book-search {
    flex: 1 1 280px;
    min-width: 0;
    max-width: 520px;
  }
  .book-search :global(input:placeholder-shown) {
    text-overflow: ellipsis;
  }

  .search {
    display: flex;
    flex: 1 1 280px;
    align-items: center;
    /* Narrower than its text on a phone: the placeholder ends in an ellipsis instead. */
    min-width: 0;
    gap: 10px;
    box-sizing: border-box;
    max-width: 520px;
    height: var(--control-height);
    padding: 0 8px 0 16px;
    border: 1px solid var(--white-08);
    border-radius: var(--radius-full);
    background: var(--white-06);
    color: var(--text-muted);
    font: inherit;
    text-align: left;
    cursor: text;
  }

  .placeholder {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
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

  .diagnostics-status {
    flex: none;
    color: var(--accent);
  }
  @media (max-width: 1200px) {
    .diagnostics-status {
      padding-inline: var(--space-2);
    }
    .diagnostics-status span {
      display: none;
    }
  }
  @media (max-width: 500px) {
    .topbar:has(.diagnostics-status) .history {
      display: none;
    }
  }

  .island {
    min-width: 0;
    margin-left: auto;
  }

  @media (max-width: 800px) {
    .topbar {
      padding-inline: 16px;
    }

    .drawer-button {
      display: inline-flex;
      flex: none;
    }
  }

  /* The shortcut takes the room of the search on a narrow screen, and a touch screen has no keys. */
  @media (max-width: 800px), (pointer: coarse) {
    kbd,
    .book-search :global(kbd) {
      display: none;
    }
  }

  /* Above a phone the search keeps room for its icon and the start of its text: from 801 px with the
     sidebar open the island (440 px) would take the rest. */
  @media (min-width: 601px) {
    .book-search,
    .search {
      min-width: 180px;
    }
  }

  /* On a phone the island shows only its record and Play/Pause (Island.svelte): it keeps that room. */
  @media (max-width: 500px) {
    .reading .history {
      display: none;
    }
  }
  @media (max-width: 600px) {
    .island {
      flex: none;
    }
  }
</style>
