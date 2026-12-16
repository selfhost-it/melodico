<script lang="ts">
  import { ALPHABET } from './letters';

  /**
   * The "Indice alfabetico" of the Albums page: a column of letters that jump to the first item of each.
   * Letters with no item are disabled. It stays on screen while the list beside it scrolls; in a
   * low window it scrolls too.
   */
  let {
    first,
    current,
    label,
    emptyLabel,
    onpick
  }: {
    /** The index of the first item of each letter (firstIndexByLetter). */
    first: ReadonlyMap<string, number>;
    /** The letter of the item in view. */
    current?: string;
    label: string;
    /** The hint of a letter with no item. */
    emptyLabel: string;
    onpick: (index: number, letter: string) => void;
  } = $props();

  let nav: HTMLElement | undefined = $state();

  // In a low window the current letter stays in view. Not with scrollIntoView, which scrolls the page too.
  $effect(() => {
    const letter = current && nav?.querySelector<HTMLElement>('[aria-current]');
    if (!nav || !letter) return;
    const { offsetTop: top, offsetHeight: height } = letter;
    nav.scrollTop = Math.min(top, Math.max(nav.scrollTop, top + height - nav.clientHeight));
  });
</script>

<nav aria-label={label} bind:this={nav}>
  {#each ALPHABET as letter (letter)}
    {@const index = first.get(letter)}
    {#if index === undefined}
      <span class="letter off" aria-disabled="true" title={emptyLabel}>{letter}</span>
    {:else}
      <button
        type="button"
        class="letter"
        aria-current={letter === current ? 'location' : undefined}
        onclick={() => onpick(index, letter)}
      >
        {letter}
      </button>
    {/if}
  {/each}
</nav>

<style>
  /* Below the bar of the page (shell/ListPage.svelte); in a low window the letters share the height,
     then scroll. It leaves room for the bottom padding of main: at the end of the page it would go up
     under the bar. */
  nav {
    position: sticky;
    top: calc(var(--bar, 0px) + 16px);
    display: flex;
    flex: none;
    flex-direction: column;
    gap: 2px;
    box-sizing: border-box;
    max-height: calc(100dvh - var(--bar, 0px) - 16px - 56px);
    overflow: hidden auto;
    padding: 6px;
    border: 1px solid var(--white-06);
    border-radius: var(--radius-2xl);
    background: var(--white-04);
    font-size: var(--font-size-md);
    line-height: 1;
    /* No room for it beside the letters. */
    scrollbar-width: none;
  }

  .letter {
    display: grid;
    place-items: center;
    flex: 0 1 28px;
    width: 32px;
    min-height: 16px;
    border: 0;
    border-radius: var(--radius-md);
    background: none;
    color: var(--text);
    font: inherit;
    font-weight: 600;
    cursor: pointer;
  }

  .letter:hover {
    background: var(--white-08);
  }

  [aria-current] {
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 700;
  }

  [aria-current]:hover {
    background: var(--accent);
  }

  .off {
    color: var(--text-disabled);
    font-weight: 500;
    cursor: default;
  }

  @media (max-width: 800px) {
    nav {
      gap: 0;
      max-height: calc(100dvh - var(--bar, 0px) - 16px - 48px);
      padding: 4px 2px;
      font-size: var(--font-size-sm);
    }

    .letter {
      width: 28px;
    }
  }

  /* A phone held sideways: the index scrolls anyway, so its letters keep the height of a finger. */
  @media (max-height: 500px) {
    .letter {
      min-height: 28px;
    }
  }
</style>
