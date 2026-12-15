<script lang="ts">
  import { ALPHABET } from './letters';

  /**
   * The "Indice alfabetico" of the Albums page: a column of letters that jump to the first item of each.
   * Letters with no item are disabled.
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
</script>

<nav aria-label={label}>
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
  nav {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 6px;
    border: 1px solid var(--white-06);
    border-radius: var(--radius-2xl);
    background: var(--white-04);
    font-size: var(--font-size-md);
    line-height: 1;
  }

  .letter {
    display: grid;
    place-items: center;
    width: 32px;
    height: 28px;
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

  /* Narrow and as tall as its place: the letters share the height of the list beside it. */
  @media (max-width: 800px) {
    nav {
      gap: 0;
      padding: 4px 2px;
      font-size: var(--font-size-sm);
    }

    .letter {
      flex: 1 1 20px;
      width: 28px;
      height: auto;
      max-height: 28px;
    }
  }
</style>
