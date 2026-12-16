<script lang="ts">
  import Icon from '../components/Icon.svelte';
  import { m } from '../paraglide/messages';
  import Island from '../player/island/Island.svelte';
  import Shortcuts from '../player/Shortcuts.svelte';
  import Palette from '../search/Palette.svelte';

  /**
   * The top bar: back and forward, the search of the library and, on the right, the
   * player island with its keyboard shortcuts. On narrow screens it opens the sidebar as a drawer.
   */
  let { ondrawer }: { ondrawer: () => void } = $props();

  let palette = $state(false);
  const mac = typeof navigator !== 'undefined' && /Mac|iPhone|iPad/.test(navigator.platform);

  // ⌘K / Ctrl+K opens the search palette from anywhere.
  function shortcut(event: KeyboardEvent) {
    if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'k') {
      event.preventDefault();
      palette = true;
    }
  }
</script>

<svelte:window onkeydown={shortcut} />

<header class="topbar">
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
  <div class="island"><Island /></div>
</header>
<Palette bind:open={palette} />
<Shortcuts />

<style>
  .topbar {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 20px 40px 0;
  }

  .drawer-button {
    display: none;
  }

  .history {
    display: flex;
    gap: 4px;
    color: var(--text-3);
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
    kbd {
      display: none;
    }
  }

  /* Above a phone the search keeps room for its icon and the start of its text: from 801 px with the
     sidebar open the island (440 px) would take the rest. */
  @media (min-width: 601px) {
    .search {
      min-width: 180px;
    }
  }

  /* On a phone the island shows only its record and Play/Pause (Island.svelte): it keeps that room. */
  @media (max-width: 600px) {
    .island {
      flex: none;
    }
  }
</style>
